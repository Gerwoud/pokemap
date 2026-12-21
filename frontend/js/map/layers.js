// The Leaflet map and its layers. Marker layers only keep what's near the view.
"use strict";

const map = L.map("map", {
  crs: L.CRS.Simple,
  minZoom: -6,
  maxZoom: 3,
  zoomSnap: 0.5,
  zoomDelta: 0.5,
  wheelPxPerZoomLevel: 90,
  attributionControl: false,
});

let tileLayer = null;
// A layer group that keeps only the markers near the view in the page. A whole region has
// thousands of Pokémon, people, items and doors, each animating; off-screen ones cost frames.
const culledGroups = [];
let cullBounds = null;
const CulledGroup = L.LayerGroup.extend({
  initialize(layers, options) {
    this._all = new Set();
    L.LayerGroup.prototype.initialize.call(this, layers, options);
    culledGroups.push(this);
  },
  _near(l) {
    if (!cullBounds) return true;
    if (l.getLatLng) return cullBounds.contains(l.getLatLng());
    if (l.getBounds) return cullBounds.intersects(l.getBounds());
    return true;
  },
  addLayer(l) {
    this._all.add(l);
    return this._near(l) ? L.LayerGroup.prototype.addLayer.call(this, l) : this;
  },
  removeLayer(l) {
    this._all.delete(l);
    return L.LayerGroup.prototype.removeLayer.call(this, l);
  },
  clearLayers() {
    this._all.clear();
    for (const l of Object.values(this._layers)) L.LayerGroup.prototype.removeLayer.call(this, l);
    return this;
  },
  getLayers() { return [...this._all]; },
  // Put in what came near, take out what went far.
  recull() {
    for (const l of this._all) {
      const shown = this.hasLayer(l), near = this._near(l);
      if (near && !shown) L.LayerGroup.prototype.addLayer.call(this, l);
      else if (!near && shown) L.LayerGroup.prototype.removeLayer.call(this, l);
    }
  },
});
const culled = () => new CulledGroup();
function recullAll() {
  cullBounds = map.getBounds().pad(0.5);
  for (const g of culledGroups) g.recull();
}
map.on("moveend", recullAll);
map.on("drag", L.Util.throttle(recullAll, 200)); // a long drag leaves the margin before it ends

const bordersLayer = L.layerGroup().addTo(map);
const weatherLayer = L.layerGroup().addTo(map);
const labelsLayer = culled().addTo(map);
const warpsLayer = culled();
const spawnsLayer = culled();
const itemsLayer = culled();
const hiddenItemsLayer = culled();
const trainersLayer = culled();
const specialsLayer = culled();
const npcsLayer = culled();
const signsLayer = culled();
const obstaclesLayer = culled();
const shopsLayer = culled();
const sightLayer = L.layerGroup().addTo(map);
const highlightLayer = L.layerGroup().addTo(map);
const heatLayer = L.layerGroup().addTo(map);
const allSightLayer = L.layerGroup().addTo(map);
const missingLayer = culled().addTo(map);
const terrainLayer = L.layerGroup().addTo(map);

const GridLayer = L.GridLayer.extend({
  createTile(coords) {
    const c = document.createElement("canvas");
    const size = this.getTileSize();
    c.width = size.x; c.height = size.y;
    const step = MT * Math.pow(2, coords.z);
    if (step >= 8) {
      const g = c.getContext("2d");
      g.strokeStyle = "rgba(0,0,0,.25)";
      g.lineWidth = 1;
      g.beginPath();
      for (let p = 0; p <= size.x; p += step) {
        g.moveTo(p + 0.5, 0); g.lineTo(p + 0.5, size.y);
        g.moveTo(0, p + 0.5); g.lineTo(size.x, p + 0.5);
      }
      g.stroke();
    }
    return c;
  },
});
const gridLayer = new GridLayer({ minZoom: -6, maxZoom: 3, zIndex: 5 });

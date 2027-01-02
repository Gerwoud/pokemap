// ---------- your own pins and notes ----------
// Right-click (or long-press on a phone) anywhere on the map to drop a pin with a note. Pins are
// kept per game in this browser, and can be exported to or imported from a JSON file.
const PIN_COLORS = [1, 2, 3, 4, 5].map((n) => tok(`pin-${n}`)); // css/tokens.css
const PIN_NAMES = ["Yellow", "Red", "Green", "Blue", "Purple"];
const pinsLayer = L.layerGroup().addTo(map);
const pinKey = () => `pokemap:pins:${state.rom.game || state.rom.id}`;
const pinsOn = () => $("#opt-pins").checked;

function pinData() {
  try { return JSON.parse(localStorage.getItem(pinKey()) || "[]"); } catch { return []; }
}
function pinSave(pins) {
  keep(pinKey(), JSON.stringify(pins));
  drawPins(state.world);
}

function pinWhere(p) {
  const w = state.rom.worlds.find((x) => x.id === p.world);
  const m = w && w.maps.find((x) => x.key === p.map);
  return m ? mapName(m.key) : w ? w.name : "";
}

function pinFormHtml(p) {
  return `<form class="pin-form" data-pin="${esc(p.id)}">
    <div class="pin-where">${esc(pinWhere(p))}</div>
    <textarea name="text" rows="3" aria-label="Your note" maxlength="500" placeholder="Your note">${esc(p.text || "")}</textarea>
    <div class="pin-colors" role="radiogroup" aria-label="Colour">${PIN_COLORS.map((c, i) => `<label style="--c:${c}" title="${PIN_NAMES[i]}"><input type="radio" name="color" value="${c}" aria-label="${PIN_NAMES[i]}"${c === (p.color || PIN_COLORS[0]) ? " checked" : ""}><span></span></label>`).join("")}</div>
    <div class="pin-buttons"><button type="submit">Save</button><button type="button" class="pin-delete">Delete</button></div>
  </form>`;
}

let pinOpen = null; // the pin whose form is open, so a new one can be saved
function openPinForm(p) {
  pinOpen = p;
  L.popup({ className: "pin-popup", minWidth: 220, autoPanPadding: [20, 20] })
    .setLatLng(ll(p.x, p.y)).setContent(pinFormHtml(p)).openOn(map);
  setTimeout(() => document.querySelector(".pin-form textarea")?.focus(), 0);
}

function drawPins(w) {
  pinsLayer.clearLayers();
  if (!w || !pinsOn()) return;
  for (const p of pinData()) {
    if (p.world !== w.id) continue;
    const mk = L.marker(ll(p.x, p.y), {
      icon: L.divIcon({ className: "pin-mark", html: `<div style="--c:${p.color || PIN_COLORS[0]}"></div>`, iconSize: [22, 30], iconAnchor: [11, 29] }),
      keyboard: false,
    });
    if (p.text) mk.bindTooltip(`<div class="pin-note">${esc(p.text)}</div>`, { direction: "top", offset: [0, -28], className: "pin-tooltip" });
    mk.on("click", () => openPinForm(p));
    mk.addTo(pinsLayer);
  }
}

map.on("contextmenu", (e) => {
  if (!state.world || !state.rom) return;
  const px = e.latlng.lng, py = -e.latlng.lat;
  const hit = mapAt(px, py);
  if (!hit) return;
  $("#opt-pins").checked = true;
  // Snap to the middle of the tile so the pin sits on what you clicked.
  const p = {
    id: Date.now().toString(36) + Math.random().toString(36).slice(2, 6),
    world: state.world.id, map: hit.m.key,
    x: Math.floor(px / MT) * MT + MT / 2, y: Math.floor(py / MT) * MT + MT / 2,
    text: "", color: PIN_COLORS[0],
  };
  openPinForm(p);
});

document.addEventListener("submit", (e) => {
  const form = e.target.closest(".pin-form");
  if (!form) return;
  e.preventDefault();
  const pins = pinData();
  const id = form.dataset.pin;
  let p = pins.find((x) => x.id === id);
  if (!p) {
    if (!pinOpen || pinOpen.id !== id) return;
    p = { ...pinOpen };
    pins.push(p);
  }
  p.text = form.elements.text.value.trim();
  p.color = form.elements.color.value;
  pinSave(pins);
  map.closePopup();
});

document.addEventListener("click", (e) => {
  const del = e.target.closest(".pin-delete");
  if (!del) return;
  const id = del.closest(".pin-form").dataset.pin;
  pinSave(pinData().filter((x) => x.id !== id));
  map.closePopup();
});

document.addEventListener("keydown", (e) => {
  if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && e.target.closest(".pin-form")) e.target.closest(".pin-form").requestSubmit();
});

$("#opt-pins").addEventListener("change", () => drawPins(state.world));

$("#pins-export").addEventListener("click", (e) => {
  e.preventDefault();
  if (!state.rom) return;
  const blob = new Blob([JSON.stringify({ game: state.rom.game, pins: pinData() }, null, 2)], { type: "application/json" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = `town-map-pins-${(state.rom.game || state.rom.id).replace(/\W+/g, "-").toLowerCase()}.json`;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
});

// A pin from a file, if it is one.
function readPin(p) {
  if (!p || !p.id || !p.world || !Number.isFinite(p.x) || !Number.isFinite(p.y)) return null;
  return { id: String(p.id), world: String(p.world), map: p.map ? String(p.map) : null, x: p.x, y: p.y, text: String(p.text || "").slice(0, 500), color: PIN_COLORS.includes(p.color) ? p.color : PIN_COLORS[0] };
}

$("#pins-import").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file || !state.rom) return;
  try {
    const got = JSON.parse(await file.text());
    const incoming = (Array.isArray(got) ? got : got.pins || []).map(readPin).filter(Boolean);
    const pins = pinData(), have = new Set(pins.map((p) => p.id));
    for (const p of incoming) if (!have.has(p.id)) pins.push(p);
    $("#opt-pins").checked = true;
    pinSave(pins);
  } catch {
    alert("That file isn't a Better Town Map pins export.");
  }
});

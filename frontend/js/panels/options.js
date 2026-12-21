// The options panel, phones, and the first-visit hint.
"use strict";

$("#opt-labels").addEventListener("change", (e) => map.getContainer().classList.toggle("hide-labels", !e.target.checked));
$("#opt-borders").addEventListener("change", (e) => e.target.checked ? bordersLayer.addTo(map) : map.removeLayer(bordersLayer));
$("#opt-warps").addEventListener("change", updateZoomClasses);
$("#opt-spawns").addEventListener("change", updateZoomClasses);
$("#opt-items").addEventListener("change", updateZoomClasses);
$("#opt-hidden").addEventListener("change", updateZoomClasses);
$("#opt-trainers").addEventListener("change", updateZoomClasses);
$("#opt-specials").addEventListener("change", updateZoomClasses);
$("#opt-shops").addEventListener("change", updateZoomClasses);
$("#opt-npcs").addEventListener("change", updateZoomClasses);
$("#opt-signs").addEventListener("change", updateZoomClasses);
$("#opt-obstacles").addEventListener("change", updateZoomClasses);
$("#opt-sight").addEventListener("change", () => drawAllSight(state.world));
$("#opt-missing").addEventListener("change", () => drawMissing(state.world));
$("#opt-terrain").addEventListener("change", () => drawTerrain(state.world));
$("#opt-anim").addEventListener("change", () => { animTiles.clear(); if (tileLayer) tileLayer.redraw(); });
$("#opt-grid").addEventListener("change", (e) => e.target.checked ? gridLayer.addTo(map) : map.removeLayer(gridLayer));

// ---------- phones ----------
// On narrow screens the sidebar is a drawer and the layers panel folds away behind a button.
const narrow = () => window.matchMedia("(max-width: 760px)").matches;
$("#menu-btn").addEventListener("click", () => {
  // Into the drawer, so Tab goes on from there (not the search box: that would pop up the keyboard).
  if (document.body.classList.toggle("sidebar-open")) { $("#sidebar").tabIndex = -1; $("#sidebar").focus({ preventScroll: true }); }
});
$("#layers-btn").addEventListener("click", () => {
  const open = document.body.classList.toggle("layers-open");
  if (!narrow()) localStorage.setItem("pokemap-layers", open ? "open" : "closed");
});
if (!narrow() && localStorage.getItem("pokemap-layers") !== "closed") document.body.classList.add("layers-open");
// Tell screen readers whether the drawer and the Show menu are open, whatever opened or closed them.
$("#menu-btn").setAttribute("aria-controls", "sidebar");
$("#layers-btn").setAttribute("aria-controls", "layers");
new MutationObserver(() => {
  $("#menu-btn").setAttribute("aria-expanded", document.body.classList.contains("sidebar-open"));
  $("#layers-btn").setAttribute("aria-expanded", document.body.classList.contains("layers-open"));
}).observe(document.body, { attributes: true, attributeFilter: ["class"] });
$("#layers-btn").setAttribute("aria-expanded", document.body.classList.contains("layers-open"));
$("#menu-btn").setAttribute("aria-expanded", "false");

document.addEventListener("keydown", (e) => {
  const typing = e.target.closest("input, textarea, select, [contenteditable]");
  // Escape closes the drawer on a phone, and the Show menu there, before anything else.
  if (e.key === "Escape" && narrow() && document.body.matches(".sidebar-open, .layers-open") && $("#dex").hidden && $("#sim").hidden) {
    const was = document.body.classList.contains("sidebar-open") ? "#menu-btn" : "#layers-btn";
    document.body.classList.remove("sidebar-open", "layers-open");
    $(was).focus();
  }
  // "/" jumps to the search box, as on many sites.
  if (e.key === "/" && !typing && !e.ctrlKey && !e.metaKey && !e.altKey) {
    e.preventDefault();
    if (narrow()) document.body.classList.add("sidebar-open");
    $("#search").focus();
    $("#search").select();
  }
});

// ---------- details for nerds ----------
const isNerd = () => $("#nerd").checked;
$("#nerd").checked = localStorage.getItem("pokemap-nerd") === "1";
document.body.classList.toggle("nerd", isNerd());
$("#nerd").addEventListener("change", () => {
  localStorage.setItem("pokemap-nerd", isNerd() ? "1" : "0");
  document.body.classList.toggle("nerd", isNerd());
  fillRomSelect();
});
function fillRomSelect() {
  $("#rom-select").innerHTML = state.roms.map((r) => {
    const game = r.game && r.game !== r.title ? `Pokémon ${r.game}` : r.title;
    // Two dumps of one game need something to tell them apart.
    const twin = state.roms.some((o) => o !== r && o.game === r.game);
    return `<option value="${esc(r.id)}">${esc(game)}${isNerd() || twin ? ` (${esc(r.code)} v1.${r.version})` : ""}</option>`;
  }).join("");
  if (state.rom) $("#rom-select").value = state.rom.id;
}

// ---------- night colours and window frame (css/tokens.css), remembered in this browser ----------
const nightQuery = matchMedia("(prefers-color-scheme: dark)");
function applyLook() {
  const saved = localStorage.getItem("pokemap-night");
  const night = saved ? saved === "1" : nightQuery.matches; // until you choose, follow the system
  document.documentElement.dataset.time = night ? "night" : "day";
  $("#opt-night").checked = night;
  const frame = localStorage.getItem("pokemap-frame") || "";
  if (frame) document.documentElement.dataset.frame = frame;
  else delete document.documentElement.dataset.frame;
  $("#opt-frame").value = frame;
}
$("#opt-night").addEventListener("change", (e) => { localStorage.setItem("pokemap-night", e.target.checked ? "1" : "0"); applyLook(); });
$("#opt-frame").addEventListener("change", (e) => { localStorage.setItem("pokemap-frame", e.target.value); applyLook(); });
nightQuery.addEventListener("change", applyLook);
applyLook();

// ---------- first visit ----------
function showHint() {
  if (localStorage.getItem("pokemap-hint")) return;
  $("#hint span").innerHTML = narrow()
    ? "<b>Tap</b> a Pokémon, trainer or item to see more, or a <b>door</b> to go inside. Pinch to zoom in."
    : "<b>Scroll</b> to zoom in. <b>Hover</b> over a Pokémon, trainer or item to see more, and <b>click a door</b> to go inside.";
  $("#hint").hidden = false;
}
$("#hint button").addEventListener("click", () => {
  $("#hint").hidden = true;
  localStorage.setItem("pokemap-hint", "seen");
});

$("#world-list").addEventListener("click", (e) => {
  // Picking a place in the list shows it: close the drawer so the map is visible.
  if (narrow() && e.target.closest("[data-world], [data-map], [data-item-map], [data-world-id]")) {
    setTimeout(() => document.body.classList.remove("sidebar-open"), 50);
  }
});

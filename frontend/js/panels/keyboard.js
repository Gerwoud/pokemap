// Using the site with the keyboard. Rows in lists are drawn as divs with a click: here they get
// Tab, Enter and the arrow keys, buttons that only show a symbol get a name, and focus isn't lost
// when a list or panel is drawn again.
"use strict";

const ROWS = ".item, .item-row, .mon, .dex-row, .mon-title[data-dex], .evo-mon, .sv-mon, .party-mon[data-dex], .sv-slot[data-dex], .sim-table tr[data-foe]";
const BOXES = "#world-list, #details, #save-card, #dex, #sim";

function readyRows(root) {
  for (const el of root.querySelectorAll(ROWS)) {
    if (el.hasAttribute("tabindex") || el.closest("summary")) continue; // a summary is focusable itself
    el.tabIndex = 0;
    if (el.tagName !== "TR") el.setAttribute("role", "button"); // a table row stays a row
  }
  for (const b of root.querySelectorAll("button:not([aria-label])")) {
    if (b.title && !/\p{L}{2}/u.test(b.textContent)) b.setAttribute("aria-label", b.title); // ×, ✦, the ball
  }
  for (const b of root.querySelectorAll(".catch")) b.setAttribute("aria-pressed", b.classList.contains("on"));
}

// What had the focus, and how to find it again once its list is drawn anew.
let lastFocus = null;
function focusKey(el) {
  const attrs = [...el.attributes].filter((a) => a.name === "id" || (a.name.startsWith("data-") && a.name !== "data-filter"));
  return attrs.length ? el.tagName.toLowerCase() + attrs.map((a) => `[${a.name}="${CSS.escape(a.value)}"]`).join("") : null;
}
document.addEventListener("focusin", (e) => {
  const box = e.target.closest(BOXES);
  lastFocus = box ? { el: e.target, box, key: focusKey(e.target) } : null;
});

// A panel that opens takes the focus, and gives it back when it closes.
const opener = new Map();
function panelShown(panel) {
  const from = document.activeElement;
  if (!panel.contains(from)) opener.set(panel, from);
  panel.tabIndex = -1;
  if (!panel.contains(from)) panel.focus({ preventScroll: true });
}
function panelHidden(panel) {
  const back = opener.get(panel);
  opener.delete(panel);
  const lost = document.activeElement === document.body || panel.contains(document.activeElement);
  if (lost && back && back.isConnected && back !== document.body) back.focus({ preventScroll: true });
}

const dirty = new Set();
const watch = new MutationObserver((list) => {
  for (const m of list) {
    const box = m.target.closest ? m.target.closest(BOXES) || m.target : m.target;
    if (m.type === "attributes" && m.target === box && (box.id === "dex" || box.id === "sim")) { // the panel itself, not a row in it
      if (box.hidden) panelHidden(box); else panelShown(box);
    }
    dirty.add(box);
  }
  for (const box of dirty) readyRows(box);
  dirty.clear();
  // The focused row was drawn again: focus the same one, or the chosen one, or the panel.
  const f = lastFocus;
  if (f && !f.el.isConnected && document.activeElement === document.body && f.box.isConnected && !f.box.hidden) {
    const again = (f.key && f.box.querySelector(f.key)) || f.box.querySelector(".item.active, .evo-mon.cur");
    if (again) again.focus({ preventScroll: true });
    else if (f.box.id === "dex" || f.box.id === "sim") f.box.focus({ preventScroll: true });
  }
});
for (const box of document.querySelectorAll(BOXES)) {
  watch.observe(box, { childList: true, subtree: true, attributes: true, attributeFilter: ["hidden"] });
  readyRows(box);
}
// The hint and the place sign are drawn once.
readyRows(document.body);

// Ticking a ball changes it everywhere it's shown.
document.addEventListener("click", (e) => {
  const ball = e.target.closest(".catch");
  if (!ball) return;
  for (const b of document.querySelectorAll(`.catch[data-catch="${ball.dataset.catch}"]`)) b.setAttribute("aria-pressed", b.classList.contains("on"));
});

// Enter or Space opens a row; up and down go to the row before or after it, like in the games' menus.
const shownRow = (el) => el.getClientRects().length > 0;
document.addEventListener("keydown", (e) => {
  const row = e.target;
  if (!(row instanceof Element) || row.tagName === "BUTTON" || !row.hasAttribute("tabindex") || !row.matches(ROWS)) return;
  if (e.key === "Enter" || e.key === " ") {
    e.preventDefault();
    row.click();
  } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    const box = row.closest(BOXES);
    if (!box) return;
    const rows = [...box.querySelectorAll("[tabindex]")].filter((r) => r.matches(ROWS) && shownRow(r));
    const next = rows[rows.indexOf(row) + (e.key === "ArrowDown" ? 1 : -1)];
    if (next) { e.preventDefault(); next.focus(); }
  }
});

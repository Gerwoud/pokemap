// When something goes wrong: a window in place of the map when there's nothing to show (showEmpty), a small
// one over it when the rest still works (showProblem). Loaded first, and it needs no other file: one that
// doesn't load is a problem too.
"use strict";

// Nothing to show: what's going on, then what to do (the .state window of the design).
function showEmpty(title, html, reload = false) {
  const box = document.querySelector("#empty");
  box.innerHTML = `<div class="state" role="alert"><b></b><p>${html}</p>${reload ? '<button type="button" class="primary">Reload the page</button>' : ""}</div>`;
  box.querySelector("b").textContent = title;
  if (reload) box.querySelector("button").addEventListener("click", () => location.reload());
  box.hidden = false;
}

// A small window at the bottom of the map. One at a time, and after you close it that's it for this visit:
// whatever goes wrong next often comes from the same thing.
let problemShown = false;
function showProblem(title, text, details = "") {
  if (problemShown) return;
  problemShown = true;
  const box = document.createElement("div");
  box.id = "problem";
  box.className = "window";
  box.setAttribute("role", "alert");
  box.innerHTML = `<b></b><p></p><div><button type="button" class="primary">Reload the page</button>
    <a class="button" target="_blank" rel="noopener" title="Opens a short form on GitHub">Report it</a><button type="button">Close</button></div>`;
  box.querySelector("b").textContent = title;
  box.querySelector("p").textContent = text;
  const [reload, close] = box.querySelectorAll("button");
  reload.addEventListener("click", () => location.reload());
  close.addEventListener("click", () => box.remove());
  const what = details ? `&what=${encodeURIComponent(`(Tell us what you were doing.)\n\nThe page's own message: ${details}`.slice(0, 1200))}` : "";
  box.querySelector("a").href = `https://github.com/Gerwoud/pokemap/issues/new?template=problem.yml${what}`;
  document.body.appendChild(box);
}

// ---------- what nobody caught ----------
let pageLeaving = false; // what was being asked stops halfway: that's no problem
let pageBroken = false; // one of the page's own files is missing, or the engine stopped: that's been said
addEventListener("pagehide", () => { pageLeaving = true; });
addEventListener("beforeunload", () => { pageLeaving = true; });
addEventListener("pageshow", () => { pageLeaving = false; });

// Not ours to report: a stopped request, a browser that won't play sound yet, and browser extensions.
function isOurs(err, file = "") {
  if (pageLeaving || pageBroken || (err && /^(AbortError|NotAllowedError)$/.test(err.name))) return false;
  if (file && !file.startsWith(location.origin)) return false;
  return !/-extension:\/\//.test((err && err.stack) || "");
}
function uncaught(err) {
  const where = /js\/[\w/.-]+\.js[^\s)]*/.exec((err && err.stack) || "");
  showProblem("Something went wrong", "The rest of the page may still work. If it acts strange, reload it: your games, pins and saves are kept.",
    `${err && err.message ? `${err.name}: ${err.message}` : err}${where ? ` (${where[0].replace(/\?v=\w+/, "")})` : ""}`);
}
addEventListener("error", (e) => {
  const el = e.target;
  if (el instanceof HTMLScriptElement || el instanceof HTMLLinkElement) {
    const from = el.src || el.href || "";
    if (pageLeaving || !from.startsWith(location.origin)) return; // the visitor counter, which ad blockers stop
    pageBroken = true;
    showEmpty("A part of the page didn't load", "Check your connection, then reload the page.", true);
  } else if (e.error && isOurs(e.error, e.filename)) uncaught(e.error);
}, true);
addEventListener("unhandledrejection", (e) => { if (isOurs(e.reason)) uncaught(e.reason); });

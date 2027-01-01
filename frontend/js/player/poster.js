// ---------- poster export ----------
// The whole world as one big PNG, like Download PNG, but with the map names, Fly tags and your
// own pins drawn in the way the site draws them: signs with a one-pixel line, notes in a window,
// the name in the game font. Rendered in the browser on a canvas, at up to twice the game's size.
const POSTER_MAX_SIDE = 16000, POSTER_MAX_AREA = 120e6;

// A frame as in css/tokens.css: rings of colour outside the box, made of offset rectangles like
// the box-shadows there. rings: [[colour, [dx, dy], ...], ...] from the outside in, in game pixels.
function posterFrame(ctx, x, y, w, h, p, rings, fill) {
  for (const [color, ...offsets] of rings) {
    ctx.fillStyle = color;
    for (const [dx, dy] of offsets) ctx.fillRect(x - dx * p, y - dy * p, w + 2 * dx * p, h + 2 * dy * p);
  }
  ctx.fillStyle = fill;
  ctx.fillRect(x, y, w, h);
}
const posterLine = (c) => [[c, [1, 0], [0, 1]]]; // --line: one line, notched corners
const posterWindow = (t) => [[t.f3, [3, 0], [0, 3], [2, 1], [1, 2]], [t.f2, [2, 0], [0, 2], [1, 1]], [t.f1, [1, 0], [0, 1]]]; // --window

// A sign with one line of text, centred on (cx, cy).
function posterSign(ctx, text, cx, cy, size, p, bg, fg, line) {
  ctx.font = `700 ${size}px ${tok("font-body")}`;
  const w = Math.ceil(ctx.measureText(text).width + size * 1.2), h = Math.ceil(size * 1.5);
  const x = Math.round(cx - w / 2), y = Math.round(cy - h / 2);
  posterFrame(ctx, x, y, w, h, p, posterLine(line), bg);
  ctx.fillStyle = fg;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(text, cx, y + h / 2 + size * 0.05);
}

// A pin: the --i-pin icon, with a dark line around it like on the map.
const PIN_PATH = new Path2D("M3 0h6v1h-6zM2 1h8v1h-8zM1 2h3v1h-3zM8 2h3v1h-3zM1 3h2v1h-2zM9 3h2v1h-2zM1 4h2v1h-2zM9 4h2v1h-2zM1 5h3v1h-3zM8 5h3v1h-3zM2 6h8v1h-8zM3 7h6v1h-6zM4 8h4v1h-4zM4 9h4v1h-4zM5 10h2v1h-2zM5 11h2v1h-2z");
function posterPin(ctx, x, y, size, color, dark) {
  const k = size / 12, left = x - size / 2, top = y - size;
  for (const [dx, dy] of [[-1, 0], [1, 0], [0, -1], [0, 1]]) {
    ctx.setTransform(k, 0, 0, k, left + dx * k, top + dy * k);
    ctx.fillStyle = dark;
    ctx.fill(PIN_PATH);
  }
  ctx.setTransform(k, 0, 0, k, left, top);
  ctx.fillStyle = color;
  ctx.fill(PIN_PATH);
  ctx.setTransform(1, 0, 0, 1, 0, 0);
}

// A note in a window above its pin, cut into lines of about 14 words' width.
function posterNote(ctx, text, x, y, size, p, t) {
  ctx.font = `${size}px ${tok("font-body")}`;
  const lines = [];
  for (const para of text.split("\n")) {
    let line = "";
    for (const word of para.split(" ")) {
      const next = line ? `${line} ${word}` : word;
      if (ctx.measureText(next).width > size * 14 && line) { lines.push(line); line = word; } else line = next;
    }
    lines.push(line);
  }
  const pad = size * 0.6, w = Math.ceil(Math.max(...lines.map((l) => ctx.measureText(l).width)) + pad * 2), h = Math.ceil(lines.length * size * 1.35 + pad * 1.4);
  const left = Math.round(x - w / 2), top = Math.round(y - h);
  posterFrame(ctx, left, top, w, h, p, posterWindow(t), t.paper);
  ctx.fillStyle = t.ink;
  ctx.textAlign = "left";
  ctx.textBaseline = "top";
  lines.forEach((l, i) => ctx.fillText(l, left + pad, top + pad * 0.7 + i * size * 1.35));
}

async function exportPoster() {
  const w = state.world;
  if (!w) return;
  const link = $("#poster"), label = link.textContent;
  link.textContent = "Drawing poster…";
  try {
    const img = new Image();
    img.src = `api/${state.rom.id}/world/${encodeURIComponent(w.id)}.png`;
    await img.decode();
    await document.fonts.load(`48px ${tok("font-game")}`).catch(() => null); // the title's font, if it hasn't been used yet
    const W = img.naturalWidth, H = img.naturalHeight;
    const s = Math.max(0.25, Math.min(2, POSTER_MAX_SIDE / Math.max(W, H), Math.sqrt(POSTER_MAX_AREA / (W * H))));
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(W * s);
    canvas.height = Math.round(H * s);
    const ctx = canvas.getContext("2d");
    ctx.imageSmoothingEnabled = false;
    // The colours of the game and time of day you're looking at, from css/tokens.css.
    const t = Object.fromEntries(["paper", "ink", "ink-2", "f1", "f2", "f3", "outline", "fly", "fly-deep", "sea", "cave", "t-dark"].map((k) => [k.replace("-", "_"), tok(k)]));
    ctx.fillStyle = w.escape ? t.cave : t.sea;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    const px = (v) => v * s;
    const pixel = Math.max(1, Math.round(px(1))); // one game pixel of a frame

    if (w.maps.length > 1) {
      for (const m of w.maps) {
        const major = m.mapType === 1 || m.mapType === 2;
        // Big enough to read on the whole poster, but never wider than the map itself.
        const size = Math.min(major ? 34 : 20, Math.max(major ? 14 : 10, Math.min(m.w, m.h) * MT * 0.09));
        const fly = major && (state.npcs.fly || []).some((f) => f.map === m.key || f.name === m.name);
        posterSign(ctx, m.name, px((m.x + m.w / 2) * MT), px((m.y + m.h / 2) * MT), px(size), pixel * (major ? 2 : 1),
          fly ? t.fly : t.paper, fly ? "#fff" : t.ink, fly ? t.fly_deep : t.outline);
      }
    }
    for (const m of w.maps) {
      for (const f of (state.npcs.fly || []).filter((ff) => ff.map === m.key)) {
        posterSign(ctx, "FLY", px((m.x + f.x) * MT + MT / 2), px((m.y + f.y) * MT + MT / 2), px(9), pixel, t.fly, "#fff", t.fly_deep);
      }
    }
    if (typeof pinData === "function" && pinsOn()) {
      for (const p of pinData().filter((pp) => pp.world === w.id)) {
        const x = px(p.x), y = px(p.y);
        posterPin(ctx, x, y, px(16), p.color || PIN_COLORS[0], t.t_dark);
        if (p.text) posterNote(ctx, p.text, x, y - px(22), px(8), pixel, t);
      }
    }
    // The place sign in the corner, as on the site.
    // as big on a poster of a whole region as on a small one
    const k = Math.max(1, Math.min(canvas.width, canvas.height) / 2400);
    const title = px(48) * k, sub = px(16) * k, pad = px(16) * k;
    ctx.font = `${title}px ${tok("font-game")}`;
    const tw = ctx.measureText(w.name).width;
    ctx.font = `${sub}px ${tok("font-body")}`;
    const credit = `${state.rom.game ? `Pokémon ${state.rom.game}` : state.rom.id} · made with Better Town Map`;
    const bw = Math.ceil(Math.max(tw, ctx.measureText(credit).width) + pad * 2), bh = Math.ceil(title + sub * 1.4 + pad * 1.6);
    const bx = Math.round(pad), by = Math.round(canvas.height - bh - pad);
    posterFrame(ctx, bx, by, bw, bh, Math.round(pixel * 2 * k), posterWindow(t), t.paper);
    ctx.textAlign = "left";
    ctx.textBaseline = "top";
    ctx.fillStyle = t.ink;
    ctx.font = `${title}px ${tok("font-game")}`;
    ctx.fillText(w.name, bx + pad, by + pad * 0.6);
    ctx.fillStyle = t.ink_2;
    ctx.font = `${sub}px ${tok("font-body")}`;
    ctx.fillText(credit, bx + pad, by + pad * 0.6 + title + sub * 0.3);

    const blob = await new Promise((res) => canvas.toBlob(res, "image/png"));
    if (!blob) throw new Error("The poster is too big for this browser. Try a smaller map.");
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `${w.name} poster.png`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 5000);
  } catch (err) {
    alert(`Couldn't draw the poster: ${err.message}`);
  } finally {
    link.textContent = label;
  }
}

$("#poster").addEventListener("click", (e) => {
  e.preventDefault();
  exportPoster();
});

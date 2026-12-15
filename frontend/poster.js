// ---------- poster export ----------
// The whole world as one big PNG, like Download PNG, but with the map names, Fly tags and your
// own pins drawn in. Rendered in the browser on a canvas, at up to twice the game's size.
const POSTER_MAX_SIDE = 16000, POSTER_MAX_AREA = 120e6;

function posterPill(ctx, text, cx, cy, size, bg, fg) {
  ctx.font = `600 ${size}px system-ui, "Segoe UI", sans-serif`;
  const w = ctx.measureText(text).width + size * 0.9, h = size * 1.55;
  ctx.fillStyle = bg;
  ctx.beginPath();
  ctx.roundRect(cx - w / 2, cy - h / 2, w, h, h / 2);
  ctx.fill();
  ctx.fillStyle = fg;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(text, cx, cy + size * 0.04);
}

function posterNote(ctx, text, x, y, size, color) {
  ctx.font = `${size}px system-ui, "Segoe UI", sans-serif`;
  const lines = [];
  for (const para of text.split("\n")) {
    let line = "";
    for (const word of para.split(" ")) {
      const next = line ? `${line} ${word}` : word;
      if (ctx.measureText(next).width > size * 14 && line) { lines.push(line); line = word; } else line = next;
    }
    lines.push(line);
  }
  const w = Math.max(...lines.map((l) => ctx.measureText(l).width)) + size, h = lines.length * size * 1.3 + size * 0.6;
  ctx.fillStyle = "rgba(16, 22, 30, .9)";
  ctx.beginPath();
  ctx.roundRect(x - w / 2, y - h, w, h, size * 0.4);
  ctx.fill();
  ctx.fillStyle = color;
  ctx.fillRect(x - w / 2, y - h, size * 0.25, h);
  ctx.fillStyle = "#e8edf3";
  ctx.textAlign = "left";
  ctx.textBaseline = "top";
  lines.forEach((l, i) => ctx.fillText(l, x - w / 2 + size * 0.6, y - h + size * 0.3 + i * size * 1.3));
}

async function exportPoster() {
  const w = state.world;
  if (!w) return;
  const link = $("#poster");
  link.textContent = "Drawing poster…";
  try {
    const img = new Image();
    img.src = `/api/${state.rom.id}/world/${encodeURIComponent(w.id)}.png`;
    await img.decode();
    const W = img.naturalWidth, H = img.naturalHeight;
    const s = Math.max(0.25, Math.min(2, POSTER_MAX_SIDE / Math.max(W, H), Math.sqrt(POSTER_MAX_AREA / (W * H))));
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(W * s);
    canvas.height = Math.round(H * s);
    const ctx = canvas.getContext("2d");
    ctx.imageSmoothingEnabled = false;
    ctx.fillStyle = "#0b0f14";
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    const px = (v) => v * s;

    if (w.maps.length > 1) {
      for (const m of w.maps) {
        const major = m.mapType === 1 || m.mapType === 2;
        // Big enough to read on the whole poster, but never wider than the map itself.
        const size = Math.min(major ? 34 : 20, Math.max(major ? 14 : 10, Math.min(m.w, m.h) * MT * 0.09));
        posterPill(ctx, m.name, px((m.x + m.w / 2) * MT), px((m.y + m.h / 2) * MT), px(size),
          major ? "rgba(16, 22, 30, .88)" : "rgba(16, 22, 30, .7)", major ? "#ffffff" : "#dfe6ee");
      }
    }
    for (const m of w.maps) {
      for (const f of (state.npcs.fly || []).filter((ff) => ff.map === m.key)) {
        posterPill(ctx, "FLY", px((m.x + f.x) * MT + MT / 2), px((m.y + f.y) * MT + MT / 2), px(9), "#2f7de1", "#ffffff");
      }
    }
    if (typeof pinData === "function" && pinsOn()) {
      for (const p of pinData().filter((pp) => pp.world === w.id)) {
        const x = px(p.x), y = px(p.y), r = px(6);
        ctx.fillStyle = p.color || "#f2c94c";
        ctx.strokeStyle = "#10161e";
        ctx.lineWidth = px(1.5);
        ctx.beginPath();
        ctx.arc(x, y - r * 1.6, r, Math.PI * 0.8, Math.PI * 2.2);
        ctx.lineTo(x, y);
        ctx.closePath();
        ctx.fill();
        ctx.stroke();
        if (p.text) posterNote(ctx, p.text, x, y - r * 3, px(7), p.color || "#f2c94c");
      }
    }
    // Title in the corner.
    ctx.textAlign = "left";
    ctx.textBaseline = "alphabetic";
    ctx.font = `700 ${px(48)}px system-ui, "Segoe UI", sans-serif`;
    ctx.fillStyle = "rgba(255, 255, 255, .9)";
    ctx.fillText(w.name, px(12), canvas.height - px(48));
    ctx.font = `${px(18)}px system-ui, "Segoe UI", sans-serif`;
    ctx.fillStyle = "rgba(255, 255, 255, .6)";
    ctx.fillText(`${state.rom.game || state.rom.id} · made with PokéMap`, px(12), canvas.height - px(20));

    const blob = await new Promise((res) => canvas.toBlob(res, "image/png"));
    if (!blob) throw new Error("The poster is too big for this browser.");
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `${w.name} poster.png`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 5000);
  } catch (err) {
    alert(`Couldn't draw the poster: ${err.message}`);
  } finally {
    link.textContent = "Download poster";
  }
}

$("#poster").addEventListener("click", (e) => {
  e.preventDefault();
  exportPoster();
});

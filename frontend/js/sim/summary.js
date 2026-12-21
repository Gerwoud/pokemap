// The game's own summary screen (FireRed and LeafGreen), filled in for one Pokémon: the info page
// with its trainer memo, and the known moves page. The pictures come from backend/gba/data/summary_art.py.
"use strict";

const SummaryScreen = (() => {
  let art = null, artRom = null;
  const picture = (url) => new Promise((ok, no) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => no(new Error(url)); i.src = url; });

  async function load() {
    if (artRom === state.rom.id) return art;
    const rom = state.rom.id, sum = (n) => picture(`/api/${rom}/summaryart/${n}.png`), bat = (n) => picture(`/api/${rom}/battleart/${n}.png`);
    const [info, page, moves, types, dark, light] = await Promise.all([
      fetch(`/api/${rom}/battleart/info`).then((r) => { if (!r.ok) throw new Error("no battle art"); return r.json(); }),
      sum("info"), sum("moves"), sum("types"), bat("darkfont"), bat("font")]);
    art = { ...info, pages: { info: page, moves }, types, dark, light };
    artRom = rom;
    return art;
  }

  const widthOf = (text) => { let w = 0; for (const c of text) w += art.widths.font[art.letters[c] ?? 0]; return w; };
  function write(g, text, x, y, light = false) {
    const sheet = light ? art.light : art.dark;
    for (const c of text) {
      const n = art.letters[c] ?? 0;
      g.drawImage(sheet, (n % 16) * 16, (n >> 4) * 16, 16, 16, x, y, 16, 16);
      x += art.widths.font[n];
    }
  }
  // words over lines of at most `width` pixels
  function lines(text, width) {
    const out = [""];
    for (const word of text.split(" ")) {
      const longer = out.at(-1) ? `${out.at(-1)} ${word}` : word;
      if (widthOf(longer) > width) out.push(word); else out[out.length - 1] = longer;
    }
    return out;
  }
  const typeIcon = (g, type, x, y) => g.drawImage(art.types, 0, type * 12, 32, 12, x, y, 32, 12);

  // mon: {species, level, moves}; memo: the trainer memo's words. Gives two 240x160 canvases.
  async function make(mon, memo) {
    await load();
    const sp = sim.data.species[mon.species], name = sp.name.toUpperCase();
    const pic = await picture(pokePicUrl(mon.species)).catch(() => null);
    const page = (which, title) => {
      const c = Object.assign(document.createElement("canvas"), { width: 240, height: 160 }), g = c.getContext("2d");
      g.imageSmoothingEnabled = false;
      g.drawImage(art.pages[which], 0, 0);
      write(g, title, 6, -1);
      write(g, `Lv${mon.level}`, 6, 18);
      write(g, name, 42, 18);
      return { c, g };
    };
    // the info page: the picture beside the facts, the memo below
    const info = page("info", "POKéMON INFO");
    if (pic) info.g.drawImage(pic, 28, 36);
    const rows = [26.5, 41.5, 56.5, 71.5, 86.5, 101.5].map((y) => Math.round(y - 8));
    write(info.g, String(mon.species).padStart(3, "0"), 170, rows[0]);
    write(info.g, name, 170, rows[1]);
    [...new Set(sp.types)].forEach((t, i) => typeIcon(info.g, t, 170 + i * 34, rows[2] + 3));
    write(info.g, "YOU", 170, rows[3]);
    write(info.g, "-----", 170, rows[4]);
    write(info.g, "NONE", 170, rows[5]);
    lines(memo, 222).slice(0, 2).forEach((l, i) => write(info.g, l, 10, 112 + i * 15));
    // the known moves page: four boxes with each move's type and name
    const moves = page("moves", "KNOWN MOVES");
    if (pic) moves.g.drawImage(pic, 28, 66);
    mon.moves.slice(0, 4).forEach((id, i) => {
      const mv = sim.data.moves[id];
      if (!mv) return;
      const y = 23 + i * 28;
      typeIcon(moves.g, mv.type, 131, y + 4);
      write(moves.g, mv.name.toUpperCase(), 166, y);
    });
    return [info.c, moves.c];
  }
  return { make, load };
})();

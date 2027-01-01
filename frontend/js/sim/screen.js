// The battle screen of the replay, put together from the game's own graphics like on the GBA (240x160).
"use strict";

const BattleScreen = (() => {
  const BARS = { green: 8, yellow: 16, red: 24 }, STATUS = { psn: 32, tox: 32, par: 40, slp: 48, frz: 56, brn: 64 }; // rows in the bars image
  const TEXT = { x: 11, y: [119, 135], w: 216 };
  const FOE = { x: 176, y: 40, box: [12, 14], bar: [40, 16], status: [8, 16], name: 7, level: 88 };
  const ME = { x: 72, y: 80, box: [126, 72], bar: [48, 16], status: [16, 24], name: 15, level: 96 };
  // Double battles, by place on the field: your left, their left, your right, their right.
  const PAIR = [
    { x: 32, y: 80, box: [127, 61], bar: [48, 16], status: [16, 16], name: 15, level: 96 },
    { x: 200, y: 40, box: [12, 3], bar: [40, 16], status: [8, 16], name: 7, level: 88 },
    { x: 90, y: 88, box: [139, 86], bar: [48, 16], status: [16, 16], name: 15, level: 96 },
    { x: 152, y: 32, box: [0, 28], bar: [40, 16], status: [8, 16], name: 7, level: 88 }];
  const SLIDE = 350, DRAIN = 700;
  let art = null, artRom = null;

  function picture(url) {
    return new Promise((ok, no) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => no(new Error(url)); i.src = url; });
  }
  const url = (name) => `api/${state.rom.id}/battleart/${name}.png`;

  async function load() {
    if (artRom === state.rom.id) return art;
    const rom = state.rom.id, names = ["boxme", "boxfoe", "pairme", "pairfoe", "textbox", "bars", "font", "smallfont"];
    const [info, ...pics] = await Promise.all([fetch(`api/${rom}/battleart/info`).then((r) => { if (!r.ok) throw new Error("no battle art"); return r.json(); }),
      ...names.map((n) => picture(url(n)))]);
    art = { ...info, ...Object.fromEntries(names.map((n, i) => [n, pics[i]])) };
    artRom = rom;
    return art;
  }

  function widthOf(font, text) {
    let w = 0;
    for (const c of text) w += art.widths[font][art.letters[c] ?? 0];
    return w;
  }
  function write(g, font, text, x, y) {
    for (const c of text) {
      const n = art.letters[c] ?? 0;
      g.drawImage(art[font], (n % 16) * 16, (n >> 4) * 16, 16, 16, x, y, 16, 16);
      x += art.widths[font][n];
    }
  }
  // Lines that fit the text box; more than two become several pages.
  function pages(text) {
    const lines = [""];
    for (const word of text.replace(/’/g, "'").split(" ")) {
      const longer = lines.at(-1) ? `${lines.at(-1)} ${word}` : word;
      if (widthOf("font", longer) > TEXT.w) lines.push(word); else lines[lines.length - 1] = longer;
    }
    return Array.from({ length: Math.ceil(lines.length / 2) }, (_, i) => lines.slice(i * 2, i * 2 + 2));
  }

  class Screen {
    // fight: {trainer, trainerPic, team, foes} (species numbers); opens with the trainer in view.
    // A wild battle has no trainer: give {scene} (the background) and no trainerPic.
    static async make(canvas, fight) {
      await load();
      const s = new Screen(), scene = fight.scene ?? art.scenes[fight.trainer] ?? 9;
      const mine = [...new Set(fight.team)], theirs = [...new Set(fight.foes)];
      const [bg, person, ...mons] = await Promise.all([picture(url(`bg${scene}`)), fight.trainerPic ? picture(fight.trainerPic) : null,
        ...mine.map((sp) => picture(url(`back${sp}`))), ...theirs.map((sp) => picture(pokePicUrl(sp)))]);
      Object.assign(s, { g: canvas.getContext("2d"), bg, person, backs: new Map(mine.map((sp, i) => [sp, mons[i]])),
        fronts: new Map(theirs.map((sp, i) => [sp, mons[mine.length + i]])), sides: [null, null], pages: [[]], since: 0, alone: true, frame: 0 });
      s.g.imageSmoothingEnabled = false;
      return s;
    }

    // One line of the log: {text, mons} as BT.replay gives them: two Pokémon, or four in a double battle. time: how long it stays on screen.
    show(text, mons, { time = 1100, still = false, trainer = false } = {}) {
      const now = performance.now();
      this.pages = pages(text);
      this.since = now;
      this.time = time;
      this.alone = trainer;
      this.sides = (mons || [null, null]).map((m, i) => {
        if (!m) return null;
        const [species, hp, max, status, level, name] = m, old = this.sides[i];
        this.fetch(species, i & 1 ? this.fronts : this.backs, i & 1);
        const same = old && old.species === species && old.name === name && old.max === max;
        const next = { species, hp, max, status, level, name, from: same ? this.hpNow(old, now) : hp, at: now, came: same ? old.came : now, fell: same ? old.fell : 0, hit: 0 };
        if (same && hp < old.hp) next.hit = now;
        if (hp > 0) next.fell = 0; else if (!next.fell) next.fell = now + (same && old.hp > 0 ? DRAIN : 0);
        if (still) Object.assign(next, { from: hp, came: 0, hit: 0, fell: hp > 0 ? 0 : 1 });
        return next;
      });
      cancelAnimationFrame(this.frame);
      this.draw(now);
    }
    // A Pokémon can turn into another one (Ditto): get its picture when it does.
    fetch(species, pics, theirs) {
      if (pics.has(species)) return;
      pics.set(species, null);
      picture(theirs ? pokePicUrl(species) : url(`back${species}`)).then((p) => pics.set(species, p), () => {});
    }
    stop() { cancelAnimationFrame(this.frame); }

    hpNow(m, now) { return m.from + (m.hp - m.from) * Math.min(1, (now - m.at) / DRAIN); }

    draw(now) {
      const g = this.g;
      now = Math.max(now, this.since);
      g.drawImage(this.bg, 0, 0);
      if (this.alone) { if (this.person) g.drawImage(this.person, FOE.x - 32, FOE.y - 32 + 8); }
      else {
        // The ones further away first: theirs, and of each pair the right one.
        const pair = this.sides.length > 2, order = pair ? [3, 1, 0, 2] : [1, 0], at = (p) => (pair ? PAIR[p] : p ? FOE : ME);
        for (const p of order) this.mon(this.sides[p], at(p), p & 1 ? this.fronts : this.backs, p & 1 ? 0 : 1, now);
        for (const p of order) this.box(this.sides[p], at(p), (pair ? "pair" : "box") + (p & 1 ? "foe" : "me"), now);
      }
      g.drawImage(art.textbox, 0, 112);
      const page = this.pages[Math.min(this.pages.length - 1, Math.floor((now - this.since) / this.time * this.pages.length))];
      page.forEach((line, i) => write(g, "font", line, TEXT.x, TEXT.y[i]));
      if (now - this.since < Math.max(this.time, DRAIN + SLIDE)) this.frame = requestAnimationFrame((t) => this.draw(t));
    }

    mon(m, at, pics, side, now) {
      if (!m || !pics.get(m.species)) return;
      const g = this.g, y = Math.min(at.y + art.y[m.species][side], 104) - 32;
      const fall = m.fell ? Math.max(0, Math.min(1, (now - m.fell) / SLIDE)) : 0, grow = Math.min(1, (now - m.came) / SLIDE);
      if (fall >= 1 || grow <= 0) return;
      if (m.hit && now - m.hit < 400 && Math.floor((now - m.hit) / 66) % 2) return; // blinks when hurt
      g.save();
      g.beginPath();
      g.rect(0, 0, 240, Math.min(112, y + 64)); // sinks away behind its own feet
      g.clip();
      const size = 64 * grow;
      g.drawImage(pics.get(m.species), at.x - size / 2, y + 64 - size + fall * 64, size, size);
      g.restore();
    }

    box(m, at, name, now) {
      if (!m || (m.fell && now > m.fell + SLIDE)) return;
      const g = this.g, [bx, by] = at.box, mine = at === ME; // the only box with HP in numbers
      g.drawImage(art[name], bx, by);
      g.fillStyle = "#fffbde"; // over FireRed's ready-made "Lv" and "/"
      g.fillRect(bx + 55, by + 6, 32, 10);
      if (mine) g.fillRect(bx + 50, by + 24, 42, 7);
      const lv = `Lv${m.level}`, hp = this.hpNow(m, now), of = hp / m.max;
      write(g, "smallfont", m.name, bx + at.name, by + 3);
      write(g, "smallfont", lv, bx + at.level - widthOf("smallfont", lv), by + 3);
      const [x, y] = at.bar, row = of > 0.5 ? BARS.green : of > 0.2 ? BARS.yellow : BARS.red;
      g.drawImage(art.bars, 0, 0, 16, 8, bx + x - 16, by + y, 16, 8);
      const px = hp > 0 ? Math.max(1, Math.floor(of * 48)) : 0;
      for (let k = 0; k < 6; k++) g.drawImage(art.bars, Math.max(0, Math.min(8, px - k * 8)) * 8, row, 8, 8, bx + x + k * 8, by + y, 8, 8);
      if (STATUS[m.status]) g.drawImage(art.bars, 0, STATUS[m.status], 20, 8, bx + at.status[0], by + at.status[1], 20, 8);
      if (mine) { const text = `${Math.ceil(hp)}/${m.max}`; write(g, "smallfont", text, bx + at.level - widthOf("smallfont", text), by + 21); }
    }
  }
  return Screen;
})();

"use strict";
// A Gen 3 battle engine: exact damage, and battles played turn by turn from a random seed. This file
// plays them one on one; double.js builds the double battles on top of it. It only computes, with the data of /api/{rom}/battle: no page, no network. The page
// and its worker (worker.js) both load it. What the trainer does is up to ai.js.
//
// Side 0 is you, side 1 the trainer. Stats are in the game's order: HP, Atk, Def, Spe, SpA, SpD.

const BT = (() => {
  const HP = 0, ATK = 1, DEF = 2, SPE = 3, SPA = 4, SPD = 5, ACC = 6, EVA = 7;
  const STAT_NAMES = ["HP", "Attack", "Defense", "Speed", "Sp. Atk", "Sp. Def", "accuracy", "evasion"];
  const [NORMAL, FIGHTING, FLYING, POISON, GROUND, ROCK, BUG, GHOST, STEEL, MYSTERY, FIRE, WATER, GRASS, ELECTRIC, PSYCHIC, ICE, DRAGON, DARK] = Array(18).keys();
  const NATURES = "Hardy Lonely Brave Adamant Naughty Bold Docile Relaxed Impish Lax Timid Hasty Serious Jolly Naive Modest Mild Quiet Bashful Rash Calm Gentle Sassy Careful Quirky".split(" ");
  const STAGE = [[10, 40], [10, 35], [10, 30], [10, 25], [10, 20], [10, 15], [10, 10], [15, 10], [20, 10], [25, 10], [30, 10], [35, 10], [40, 10]];
  const ACC_STAGE = [[33, 100], [36, 100], [43, 100], [50, 100], [60, 100], [75, 100], [1, 1], [133, 100], [166, 100], [2, 1], [233, 100], [133, 50], [3, 1]];
  const CRIT = [16, 8, 4, 3, 2];
  // Abilities, by the game's numbers
  const AB = { DRIZZLE: 2, SPEED_BOOST: 3, BATTLE_ARMOR: 4, STURDY: 5, DAMP: 6, LIMBER: 7, SAND_VEIL: 8, STATIC: 9, VOLT_ABSORB: 10, WATER_ABSORB: 11,
    OBLIVIOUS: 12, CLOUD_NINE: 13, COMPOUND_EYES: 14, INSOMNIA: 15, IMMUNITY: 17, FLASH_FIRE: 18, SHIELD_DUST: 19, OWN_TEMPO: 20, SUCTION_CUPS: 21, INTIMIDATE: 22,
    SHADOW_TAG: 23, ROUGH_SKIN: 24, WONDER_GUARD: 25, LEVITATE: 26, EFFECT_SPORE: 27, SYNCHRONIZE: 28, CLEAR_BODY: 29, NATURAL_CURE: 30, SERENE_GRACE: 32,
    SWIFT_SWIM: 33, CHLOROPHYLL: 34, TRACE: 36, HUGE_POWER: 37, POISON_POINT: 38, LIGHTNING_ROD: 31, INNER_FOCUS: 39, MAGMA_ARMOR: 40, WATER_VEIL: 41, MAGNET_PULL: 42, SOUNDPROOF: 43,
    RAIN_DISH: 44, SAND_STREAM: 45, THICK_FAT: 47, EARLY_BIRD: 48, FLAME_BODY: 49, KEEN_EYE: 51, HYPER_CUTTER: 52, TRUANT: 54, HUSTLE: 55, CUTE_CHARM: 56,
    STICKY_HOLD: 60, SHED_SKIN: 61, GUTS: 62, MARVEL_SCALE: 63, LIQUID_OOZE: 64, OVERGROW: 65, BLAZE: 66, TORRENT: 67, SWARM: 68, ROCK_HEAD: 69, DROUGHT: 70,
    ARENA_TRAP: 71, VITAL_SPIRIT: 72, WHITE_SMOKE: 73, PURE_POWER: 74, SHELL_ARMOR: 75, AIR_LOCK: 77 };
  // Held items: "+10% to a type", and the ones with their own rule
  const TYPE_ITEM = { 188: BUG, 199: STEEL, 203: GROUND, 204: ROCK, 205: GRASS, 206: DARK, 207: FIGHTING, 208: ELECTRIC, 209: WATER, 210: FLYING, 211: POISON,
    212: ICE, 213: GHOST, 214: PSYCHIC, 215: FIRE, 216: DRAGON, 217: NORMAL, 220: WATER };
  const IT = { ORAN: 139, SITRUS: 142, LUM: 141, PERSIM: 140, BRIGHT_POWDER: 179, WHITE_HERB: 180, MACHO_BRACE: 181, QUICK_CLAW: 183, CHOICE_BAND: 186, KINGS_ROCK: 187,
    SOUL_DEW: 191, DEEP_TOOTH: 192, DEEP_SCALE: 193, FOCUS_BAND: 196, SCOPE_LENS: 198, LEFTOVERS: 200, LIGHT_BALL: 202, SEA_INCENSE: 220, SHELL_BELL: 219, LAX_INCENSE: 221,
    LUCKY_PUNCH: 222, METAL_POWDER: 223, THICK_CLUB: 224, STICK: 225 };
  const CURE_BERRY = { 133: "par", 134: "slp", 135: "psn", 136: "brn", 137: "frz" };
  const PINCH_BERRY = { 168: ATK, 169: DEF, 170: SPE, 171: SPA, 172: SPD };
  const HEAL_ITEM = { 13: 20, 22: 50, 21: 200, 20: 999, 19: 999, 26: 50, 27: 60, 28: 80, 29: 100 }; // Potions, drinks and MooMoo Milk
  const X_ITEM = { 75: ATK, 76: DEF, 77: SPE, 78: ACC, 79: SPA };
  const SOUND = new Set([45, 46, 47, 48, 103, 173, 253, 304, 319, 320]); // Growl, Roar, Sing, Supersonic, Screech, Snore, Uproar...
  const STRUGGLE = 165;
  const BOTH_FOES = 8; // a move's target: both Pokémon across from you
  // Move effects this engine leaves out. They do nothing here, and the page says so.
  const LEFT_OUT = new Set([9, 26, 30, 82, 86, 93, 95, 100, 143, 154, 172, 173, 176, 177, 178, 180, 183, 184, 191, 192, 194, 195, 213]);
  // Effects that only change stages: [stat, amount, whose (0 user, 1 target)]
  const STAGE_MOVE = { 10: [[ATK, 1, 0]], 11: [[DEF, 1, 0]], 12: [[SPE, 1, 0]], 13: [[SPA, 1, 0]], 14: [[SPD, 1, 0]], 15: [[ACC, 1, 0]], 16: [[EVA, 1, 0]],
    18: [[ATK, -1, 1]], 19: [[DEF, -1, 1]], 20: [[SPE, -1, 1]], 21: [[SPA, -1, 1]], 22: [[SPD, -1, 1]], 23: [[ACC, -1, 1]], 24: [[EVA, -1, 1]],
    50: [[ATK, 2, 0]], 51: [[DEF, 2, 0]], 52: [[SPE, 2, 0]], 53: [[SPA, 2, 0]], 54: [[SPD, 2, 0]], 55: [[ACC, 2, 0]], 56: [[EVA, 2, 0]],
    58: [[ATK, -2, 1]], 59: [[DEF, -2, 1]], 60: [[SPE, -2, 1]], 61: [[SPA, -2, 1]], 62: [[SPD, -2, 1]], 63: [[ACC, -2, 1]], 64: [[EVA, -2, 1]],
    108: [[EVA, 1, 0]], 156: [[DEF, 1, 0]], 205: [[ATK, -1, 1], [DEF, -1, 1]], 206: [[DEF, 1, 0], [SPD, 1, 0]], 208: [[ATK, 1, 0], [DEF, 1, 0]],
    211: [[SPA, 1, 0], [SPD, 1, 0]], 212: [[ATK, 1, 0], [SPE, 1, 0]] };
  // Extra effects of moves that also hit, by chance
  const HIT_STATUS = { 2: "psn", 4: "brn", 5: "frz", 6: "par", 77: "psn", 125: "brn", 152: "par", 155: "par", 200: "brn", 202: "tox", 209: "psn" };
  const HIT_STAGE = { 68: [ATK, -1, 1], 69: [DEF, -1, 1], 70: [SPE, -1, 1], 71: [SPA, -1, 1], 72: [SPD, -1, 1], 73: [ACC, -1, 1], 74: [EVA, -1, 1], 138: [DEF, 1, 0], 139: [ATK, 1, 0] };
  const FLINCH = new Set([31, 75, 92, 146, 150, 158]);
  const STATUS_MOVE = { 1: "slp", 33: "tox", 66: "psn", 67: "par", 167: "brn" };
  const STATUS_TEXT = { slp: "fell asleep", psn: "was poisoned", tox: "was badly poisoned", brn: "was burned", par: "is paralyzed", frz: "was frozen solid" };
  const ON_FOE = new Set([28, 49, 57, 84, 90, 91, 94, 106, 107, 113, 118, 120, 165, 166, 168, 175, 187, 199]); // support moves aimed at the other side
  const HEALS = new Set([32, 132, 133, 134, 157]);
  const CHARGES = new Set([39, 75, 145, 151, 155]); // Razor Wind, Sky Attack, Skull Bash, SolarBeam, Fly/Dig/Dive
  const ALWAYS_HITS = new Set([17, 78]); // Swift, Vital Throw
  const FIXED = new Set([38, 40, 41, 87, 88, 89, 130, 144, 189]); // damage that ignores stats
  const AWAY_HIT = { 147: "dig", 149: "fly", 146: "fly", 152: "fly" }; // moves that reach someone who is away
  const HITS = { 29: 3, 44: 2, 77: 2, 104: 3 };
  const WEATHER_MOVE = { 115: "sand", 136: "rain", 137: "sun", 164: "hail" };

  const floor = Math.floor;
  const isPhysical = (type) => type < MYSTERY;
  const NONE = Object.freeze({});
  const NO_STAGES = Object.freeze([0, 0, 0, 0, 0, 0, 0, 0]);
  const hasType = (mon, t) => mon.types[0] === t || mon.types[1] === t;
  const staged = (v, s) => floor((v * STAGE[s + 6][0]) / STAGE[s + 6][1]);
  const fine = (m) => m.hp / m.max;

  // ---------- Pokémon ----------
  // {species, level, ivs[6], evs[6], nature, ability, item, moves[], happiness} -> one ready for battle
  function makeMon(data, m) {
    const sp = data.species[m.species];
    const ivs = m.ivs || Array(6).fill(m.iv ?? 31), evs = m.evs || Array(6).fill(0), nature = m.nature ?? 0;
    const up = floor(nature / 5) + 1, down = (nature % 5) + 1; // which of Atk, Def, Spe, SpA, SpD
    const stats = sp.stats.map((base, i) => {
      const n = floor(((2 * base + ivs[i] + floor(evs[i] / 4)) * m.level) / 100);
      if (i === HP) return m.species === 303 ? 1 : n + m.level + 10; // Shedinja
      return up === down ? n + 5 : i === up ? floor(((n + 5) * 110) / 100) : i === down ? floor(((n + 5) * 90) / 100) : n + 5;
    });
    const moves = (m.moves || []).filter((id) => data.moves[id]);
    const gender = sp.gender === 255 ? "" : sp.gender === 0 ? "m" : sp.gender === 254 ? "f" : m.gender || (((m.species * 7 + m.level) & 255) < sp.gender ? "f" : "m");
    const ability = m.ability ?? sp.abilities[0] ?? 0;
    return { species: m.species, name: m.name || sp.name, level: m.level, stats, types: sp.types.slice(), ability, item: m.item || 0, moves,
      pp: moves.map((id) => data.moves[id].pp), hp: stats[HP], max: stats[HP], status: "", sleep: 0, tox: 0, ivs, happiness: m.happiness ?? 70, weight: sp.weight, gender,
      own: { types: sp.types, ability } };
  }

  // ---------- damage ----------
  // Multiplier of a type against a Pokémon, for reasoning (1 = normal). Not used for the damage itself.
  function typeMod(data, type, mon, foresight) {
    if (type === GROUND && mon.ability === AB.LEVITATE) return 0;
    if ((mon.ability === AB.VOLT_ABSORB && type === ELECTRIC) || (mon.ability === AB.WATER_ABSORB && type === WATER) || (mon.ability === AB.FLASH_FIRE && type === FIRE)) return 0;
    let x = 1;
    for (const [a, d, m] of data.chart) {
      if (a !== type || (foresight && m === 0 && d === GHOST)) continue;
      if (mon.types[0] === d) x *= m / 10;
      if (mon.types[1] === d && mon.types[1] !== mon.types[0]) x *= m / 10;
    }
    return mon.ability === AB.WONDER_GUARD && x <= 1 && type !== MYSTERY ? 0 : x;
  }

  function hiddenPower(ivs) {
    let t = 0, p = 0;
    for (let i = 0; i < 6; i++) { t += (ivs[i] & 1) << i; p += ((ivs[i] >> 1) & 1) << i; }
    let type = floor((t * 15) / 63) + 1;
    if (type >= MYSTERY) type++;
    return { type, power: floor((p * 40) / 63) + 30 };
  }

  // A move's type and power as used now.
  function moveFacts(data, id, a, d, st) {
    const mv = data.moves[id], av = a.vol || NONE, w = st.weather;
    let { type, power } = mv;
    switch (mv.effect) {
      case 135: return hiddenPower(a.ivs);
      case 99: { const n = floor((a.hp * 48) / a.max); power = n <= 1 ? 200 : n <= 4 ? 150 : n <= 9 ? 100 : n <= 16 ? 80 : n <= 32 ? 40 : 20; break; } // Flail, Reversal
      case 121: power = floor((10 * a.happiness) / 25); break;
      case 123: power = floor((10 * (255 - a.happiness)) / 25); break;
      case 190: power = Math.max(1, floor((power * a.hp) / a.max)); break; // Eruption, Water Spout
      case 196: { const kg = d.weight; power = kg < 100 ? 20 : kg < 250 ? 40 : kg < 500 ? 60 : kg < 1000 ? 80 : kg < 2000 ? 100 : 120; break; }
      case 203: if (w) type = { rain: WATER, sun: FIRE, hail: ICE, sand: ROCK }[w]; break;
      case 117: power <<= Math.min(4, av.rollout || 0); if (av.curl) power *= 2; break;
      case 119: power <<= Math.min(4, av.fury || 0); break;
      case 161: power = 100 * (av.stock || 0); break;
      case 126: power = av.power || 71; break; // Magnitude, Present: rolled when used, else the average
      case 122: power = av.power || 52; break;
      case 104: power = av.power || 10; break;
    }
    return { type, power };
  }

  // The game's plain damage formula for a type and power, before anything about the matchup.
  function plainDamage(type, power, effect, a, d, st, crit, target = 0) {
    const as = a.stages || NO_STAGES, ds = d.stages || NO_STAGES, av = a.vol || NONE, dv = d.vol || NONE, side = d.side || NONE;
    const phys = isPhysical(type), badge = st.badges || 0;
    // Double battles: with two Pokémon behind it a wall stops a third, and a move that hits both does half to each.
    const two = !!st.two && st.two[d.mine ? 0 : 1], walled = (n) => (two ? 2 * floor(n / 3) : floor(n / 2));
    let atk = a.stats[ATK], def = d.stats[DEF], spa = a.stats[SPA], spd = d.stats[SPD];
    if (a.ability === AB.HUGE_POWER || a.ability === AB.PURE_POWER) atk *= 2;
    if (a.mine) { if (badge >= 1) atk = floor((atk * 110) / 100); if (badge >= 7) spa = floor((spa * 110) / 100); }
    if (d.mine) { if (badge >= 5) def = floor((def * 110) / 100); if (badge >= 7) spd = floor((spd * 110) / 100); }
    if (TYPE_ITEM[a.item] === type) {
      const more = a.item === IT.SEA_INCENSE ? 105 : 110;
      if (phys) atk = floor((atk * more) / 100); else spa = floor((spa * more) / 100);
    }
    if (a.item === IT.CHOICE_BAND) atk = floor((atk * 150) / 100);
    if (a.item === IT.SOUL_DEW && (a.species === 407 || a.species === 408)) spa = floor((spa * 150) / 100); // Latias, Latios
    if (d.item === IT.SOUL_DEW && (d.species === 407 || d.species === 408)) spd = floor((spd * 150) / 100);
    if (a.item === IT.DEEP_TOOTH && a.species === 373) spa *= 2; // Clamperl
    if (d.item === IT.DEEP_SCALE && d.species === 373) spd *= 2;
    if (a.item === IT.LIGHT_BALL && a.species === 25) spa *= 2;
    if (d.item === IT.METAL_POWDER && d.species === 132) def *= 2;
    if (a.item === IT.THICK_CLUB && (a.species === 104 || a.species === 105)) atk *= 2;
    if (d.ability === AB.THICK_FAT && (type === FIRE || type === ICE)) spa = floor(spa / 2);
    if (a.ability === AB.HUSTLE) atk = floor((atk * 150) / 100);
    if (a.ability === AB.GUTS && a.status) atk = floor((atk * 150) / 100);
    if (d.ability === AB.MARVEL_SCALE && d.status) def = floor((def * 150) / 100);
    if (type === ELECTRIC && (av.mudSport || dv.mudSport)) power = floor(power / 2);
    if (type === FIRE && (av.waterSport || dv.waterSport)) power = floor(power / 2);
    if (a.hp <= floor(a.max / 3)) {
      const pinch = type === GRASS ? AB.OVERGROW : type === FIRE ? AB.BLAZE : type === WATER ? AB.TORRENT : type === BUG ? AB.SWARM : -1;
      if (a.ability === pinch) power = floor((150 * power) / 100);
    }
    if (effect === 7) def = floor(def / 2); // Explosion

    // A critical hit ignores lowered attack and raised defense.
    const hit = phys ? (crit && as[ATK] <= 0 ? atk : staged(atk, as[ATK])) : (crit && as[SPA] <= 0 ? spa : staged(spa, as[SPA]));
    const wall = phys ? (crit && ds[DEF] >= 0 ? def : staged(def, ds[DEF])) : (crit && ds[SPD] >= 0 ? spd : staged(spd, ds[SPD]));
    let dmg = floor(floor((hit * power * (floor((2 * a.level) / 5) + 2)) / Math.max(1, wall)) / 50);
    if (phys) {
      if (a.status === "brn" && a.ability !== AB.GUTS) dmg = floor(dmg / 2);
      if (side.reflect && !crit) dmg = walled(dmg);
      if (two && target === BOTH_FOES) dmg = floor(dmg / 2);
      if (dmg === 0) dmg = 1;
    } else {
      if (side.lightScreen && !crit) dmg = walled(dmg);
      if (two && target === BOTH_FOES) dmg = floor(dmg / 2);
      const w = st.weather;
      if (w === "rain") { if (type === FIRE) dmg = floor(dmg / 2); else if (type === WATER) dmg = floor((15 * dmg) / 10); }
      if (w && w !== "sun" && effect === 151) dmg = floor(dmg / 2);
      if (w === "sun") { if (type === FIRE) dmg = floor((15 * dmg) / 10); else if (type === WATER) dmg = floor(dmg / 2); }
      if (av.flashFire && type === FIRE) dmg = floor((15 * dmg) / 10);
    }
    return dmg + 2;
  }

  // Damage before the 85-100% roll, 0 = no effect. a and d may carry stages, vol and side;
  // st is {weather, badges you have}. Follows the game's steps, rounding down after each.
  function baseDamage(data, id, a, d, st, crit) {
    const mv = data.moves[id], { type, power } = moveFacts(data, id, a, d, st);
    if (!power || d.hp <= 0) return 0;
    const av = a.vol || NONE, dv = d.vol || NONE;
    let dmg = plainDamage(type, power, mv.effect, a, d, st, crit, mv.target);
    // Moves that double in the right circumstances
    let times = crit ? 2 : 1;
    if (mv.effect === 169 && ["brn", "psn", "tox", "par"].includes(a.status)) times *= 2; // Facade
    if (mv.effect === 203 && st.weather) times *= 2; // Weather Ball
    if (mv.effect === 171 && d.status === "par") times *= 2; // SmellingSalt
    if (mv.effect === 185 && av.hurt) times *= 2; // Revenge
    if (mv.effect === 128 && dv.leaving) times *= 2; // Pursuit
    if (mv.effect === 150 && dv.minimized) times *= 2; // Stomp
    if (dv.away && mv.effect !== 152 && AWAY_HIT[mv.effect] === dv.away) times *= 2;
    dmg *= times;
    if (av.charged && type === ELECTRIC) dmg *= 2;
    if (av.helped) dmg = floor((dmg * 15) / 10); // Helping Hand
    if (id === STRUGGLE) return dmg;
    // Same-type bonus, then each line of the type chart in order
    if (type === GROUND && d.ability === AB.LEVITATE) return 0;
    if (d.ability === AB.WONDER_GUARD && typeMod(data, type, d, dv.foresight) === 0) return 0;
    if (hasType(a, type)) dmg = floor((dmg * 15) / 10);
    for (const [t, on, m] of data.chart) {
      if (t !== type || (dv.foresight && m === 0 && on === GHOST)) continue;
      for (let k = 0; k < (d.types[0] === d.types[1] ? 1 : 2); k++) {
        if (d.types[k] !== on) continue;
        if (m === 0) return 0;
        dmg = Math.max(1, floor((dmg * m) / 10));
      }
    }
    return dmg;
  }
  const roll = (base, r) => (base ? Math.max(1, floor((base * r) / 100)) : 0);

  // [least, most] for damage that doesn't come from stats, or null.
  function fixedDamage(data, id, a, d) {
    const mv = data.moves[id];
    if (!FIXED.has(mv.effect)) return null;
    if (typeMod(data, mv.type, d) === 0) return [0, 0];
    switch (mv.effect) {
      case 41: return [40, 40];
      case 130: return [20, 20];
      case 87: return [a.level, a.level];
      case 40: { const n = Math.max(1, floor(d.hp / 2)); return [n, n]; }
      case 88: return [Math.max(1, floor(a.level / 2)), floor((a.level * 3) / 2)];
      case 189: { const n = Math.max(0, d.hp - a.hp); return [n, n]; }
      case 38: return d.ability === AB.STURDY || d.level > a.level ? [0, 0] : [d.hp, d.hp];
      default: return [0, 0]; // Counter and Mirror Coat depend on the turn
    }
  }

  // What the trainers' AI goes by: the move as printed, without rules like Magnitude's or Facade's.
  function moveBase(data, id, a, d, st) {
    const mv = data.moves[id] || { type: 0, power: 0, effect: 0 }, dmg = plainDamage(mv.type, mv.power, mv.effect, a, d, st, false, mv.target);
    return a.vol.charged && mv.type === ELECTRIC ? dmg * 2 : dmg;
  }
  // The same-type bonus and type chart on their own: {dmg, none: doesn't affect it}
  function typeStep(data, id, a, d, dmg) {
    const { type } = data.moves[id];
    let none = type === GROUND && d.ability === AB.LEVITATE;
    if (hasType(a, type)) dmg = floor((dmg * 15) / 10);
    if (none) return { dmg, none };
    for (const [t, on, m] of data.chart) {
      if (t !== type || (d.vol.foresight && m === 0 && on === GHOST)) continue;
      for (let k = 0; k < (d.types[0] === d.types[1] ? 1 : 2); k++) {
        if (d.types[k] !== on) continue;
        dmg = floor((dmg * m) / 10);
        if (m === 0) none = true; else if (!dmg) dmg = 1;
      }
    }
    return { dmg, none };
  }

  // Abilities that stop a damaging move completely: how, or "".
  function blocked(data, id, a, d, st) {
    const { type } = moveFacts(data, id, a, d, st);
    if (d.ability === AB.VOLT_ABSORB && type === ELECTRIC) return "heal";
    if (d.ability === AB.WATER_ABSORB && type === WATER) return "heal";
    if (d.ability === AB.FLASH_FIRE && type === FIRE && d.status !== "frz") return "fire";
    if (d.ability === AB.SOUNDPROOF && SOUND.has(id)) return "sound";
    if (data.moves[id].effect === 7 && (d.ability === AB.DAMP || a.ability === AB.DAMP)) return "damp";
    return "";
  }

  // For showing: the least and most damage of one use without a critical hit.
  function damageRange(data, id, a, d, st = {}) {
    const fixed = fixedDamage(data, id, a, d), e = data.moves[id].effect;
    if (fixed) return { min: fixed[0], max: fixed[1] };
    const base = blocked(data, id, a, d, st) ? 0 : baseDamage(data, id, a, d, st, false);
    return { min: roll(base, 85) * (e === 29 ? 2 : HITS[e] || 1), max: roll(base, 100) * (e === 29 ? 5 : HITS[e] || 1) };
  }

  // Average damage of a use, counting misses, several hits and critical hits.
  function expected(data, id, a, d, st) {
    const mv = data.moves[id], e = mv.effect, fixed = fixedDamage(data, id, a, d);
    let dmg;
    if (fixed) dmg = (fixed[0] + fixed[1]) / 2;
    else {
      if (!mv.power || blocked(data, id, a, d, st)) return 0;
      if ((e === 8 && d.status !== "slp") || (e === 92 && a.status !== "slp") || (e === 158 && a.vol && a.vol.old)) return 0;
      dmg = baseDamage(data, id, a, d, st, false) * 0.925 * (HITS[e] || 1) * 1.06;
      if (e === 80 || (CHARGES.has(e) && !(e === 151 && st.weather === "sun"))) dmg *= 0.55; // takes two turns
      if (e === 170) dmg *= 0.3; // Focus Punch
      if (e === 148) dmg *= 0.5; // Future Sight
    }
    return dmg && dmg * chanceToHit(data, id, a, d, st);
  }

  function chanceToHit(data, id, a, d, st) {
    const mv = data.moves[id], w = st.weather;
    if (!mv.acc || ALWAYS_HITS.has(mv.effect) || (a.vol || NONE).lockOn) return 1;
    if (mv.effect === 38) return Math.max(0, Math.min(1, (mv.acc + a.level - d.level) / 100));
    if (mv.effect === 152 && w === "rain") return 1; // Thunder
    const as = a.stages || NO_STAGES, ds = d.stages || NO_STAGES;
    const [n, m] = ACC_STAGE[Math.max(0, Math.min(12, as[ACC] + 6 - ((d.vol || NONE).foresight ? 0 : ds[EVA])))];
    let c = floor((n * (mv.effect === 152 && w === "sun" ? 50 : mv.acc)) / m);
    if (a.ability === AB.COMPOUND_EYES) c = floor((c * 130) / 100);
    if (d.ability === AB.SAND_VEIL && w === "sand") c = floor((c * 80) / 100);
    if (a.ability === AB.HUSTLE && isPhysical(mv.type)) c = floor((c * 80) / 100);
    if (d.item === IT.BRIGHT_POWDER) c = floor((c * 90) / 100);
    if (d.item === IT.LAX_INCENSE) c = floor((c * 95) / 100);
    return Math.min(100, c) / 100;
  }

  function speedOf(mon, st) {
    let s = mon.stats[SPE];
    if ((mon.ability === AB.SWIFT_SWIM && st.weather === "rain") || (mon.ability === AB.CHLOROPHYLL && st.weather === "sun")) s *= 2;
    s = staged(s, (mon.stages || NO_STAGES)[SPE]);
    if (mon.mine && (st.badges || 0) >= 3) s = floor((s * 110) / 100);
    if (mon.item === IT.MACHO_BRACE) s = floor(s / 2);
    return mon.status === "par" ? floor(s / 4) : s;
  }

  // ---------- one battle ----------
  // teams: [yours, theirs] as makeMon input. opts: {seed, badges, ai, items, log, names}
  class Battle {
    constructor(data, teams, opts = {}) {
      this.data = data;
      this.s = (opts.seed ?? 1) >>> 0;
      this.ai = opts.ai ?? 7;
      this.st = { weather: "", turns: 0, badges: opts.badges || 0 };
      this.log = opts.log ? [] : null;
      this.turn = 0;
      this.who = opts.names || ["You", "The trainer"];
      this.sides = teams.map((team, i) => {
        const side = { mons: team.map((m) => makeMon(data, m)), at: 0, spikes: 0, seen: [], shown: 0, items: i ? (opts.items || []).slice() : [], switched: 0 };
        for (const mon of side.mons) Object.assign(mon, { mine: i === 0, side, stages: NO_STAGES.slice(), vol: { here: true }, dealt: 0, kos: 0 });
        return side;
      });
    }
    // Small seeded generator (mulberry32): the same seed always gives the same battle.
    rnd(n) {
      this.s = (this.s + 0x6d2b79f5) >>> 0;
      let t = this.s;
      t = Math.imul(t ^ (t >>> 15), t | 1);
      t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
      return ((t ^ (t >>> 14)) >>> 0) % n;
    }
    // An ability that did something: the trainer knows it from now on.
    show(mon) { mon.side.shown = mon.ability; }
    // In its first turn since it came in (Fake Out works, trainers use their X items).
    isNew(mon) { return !mon.vol.old; }
    chance(pct) { return this.rnd(100) < pct; }
    say(text) {
      if (this.log) this.log.push({ turn: this.turn, text, mons: this.sides.map((s) => { const m = s.mons[s.at]; return [m.species, m.hp, m.max, m.status, m.level, m.name]; }) });
    }
    // What the trainer remembers about a Pokémon's place on the field: its ability, moves and used item.
    memo(mon) { return mon.side; }
    // The Pokémon fighting next to this one: nobody, in a single battle.
    partner() { return null; }
    // The Pokémon the trainer compares its team with: when thinking about switching, who last hit it,
    // and when picking a replacement.
    foes() { return [this.act(0)]; }
    lastHitter() { return this.act(0); }
    facing() { return this.act(0); }
    act(i) { return this.sides[i].mons[this.sides[i].at]; }
    name(mon) { return mon.mine ? mon.name : `The foe's ${mon.name}`; }

    start() {
      this.announce(1); this.announce(0);
      const faster = speedOf(this.act(0), this.st) >= speedOf(this.act(1), this.st) ? 0 : 1;
      this.onEnter(faster); this.onEnter(1 - faster);
    }
    run(maxTurns = 300) {
      this.start();
      while (this.turn < maxTurns && !this.over()) this.step();
      const left = this.sides.map((s) => s.mons.filter((m) => m.hp > 0).length);
      // When both sides go down at once, the game counts it as a loss.
      return { win: left[1] === 0 && left[0] > 0 ? 1 : 0, left, turns: this.turn, drawn: left[0] > 0 && left[1] > 0 };
    }
    over() { return this.sides.some((s) => s.mons.every((m) => m.hp <= 0)); }

    // ---------- coming in and out ----------
    announce(i) { this.say(i ? `${this.who[1]} sent out ${this.act(i).name}!` : `Go! ${this.act(i).name}!`); }
    onEnter(i) {
      const mon = this.act(i), foe = this.act(1 - i), side = this.sides[i];
      if (mon.hp <= 0) return;
      if (side.spikes && !hasType(mon, FLYING) && mon.ability !== AB.LEVITATE) {
        this.hurt(mon, floor(mon.max / [0, 8, 6, 4][side.spikes]), `${this.name(mon)} is hurt by Spikes!`);
        if (mon.hp <= 0) return;
      }
      if (mon.ability === AB.TRACE && foe.hp > 0) mon.ability = foe.ability;
      const w = { [AB.DRIZZLE]: "rain", [AB.DROUGHT]: "sun", [AB.SAND_STREAM]: "sand" }[mon.ability];
      if (w && this.st.weather !== w) { this.st.weather = w; this.st.turns = Infinity; this.show(mon); this.say(`${this.name(mon)}'s ability changed the weather!`); }
      if (mon.ability === AB.INTIMIDATE && foe.hp > 0 && !foe.vol.sub) { this.show(mon); this.stage(foe, ATK, -1, mon); }
      this.cureByAbility(mon);
    }
    swap(i, to, baton) {
      const side = this.sides[i], out = side.mons[side.at];
      if (out.ability === AB.NATURAL_CURE) out.status = "";
      const { sub, confused, focus, seeded, ingrain, curse, perish } = out.vol, stages = out.stages;
      this.reset(out);
      out.tox = 0;
      side.at = to;
      if (this.data.ai && !this.data.ai.kanto) side.shown = 0; // the games before Emerald forget to forget it
      const mon = side.mons[to];
      this.reset(mon);
      if (baton) { mon.stages = stages; mon.vol = { sub, confused, focus, seeded, ingrain, curse, perish }; }
      const foe = this.act(1 - i);
      delete foe.vol.trap; delete foe.vol.meanLook; delete foe.vol.love;
      this.announce(i);
      this.onEnter(i);
    }
    reset(mon) {
      mon.stages = NO_STAGES.slice();
      mon.vol = {};
      if (mon.asWas) { Object.assign(mon, mon.asWas); delete mon.asWas; }
      mon.types = mon.own.types.slice();
      mon.ability = mon.own.ability;
    }
    canSwitch(i) {
      const mon = this.act(i), foe = this.act(1 - i);
      if (mon.vol.trap || mon.vol.meanLook || mon.vol.ingrain) return false;
      if (foe.hp <= 0) return true;
      if (foe.ability === AB.SHADOW_TAG) return false;
      if (foe.ability === AB.ARENA_TRAP && !hasType(mon, FLYING) && mon.ability !== AB.LEVITATE) return false;
      return !(foe.ability === AB.MAGNET_PULL && hasType(mon, STEEL));
    }
    bench(i) { const s = this.sides[i]; return s.mons.map((_, k) => k).filter((k) => k !== s.at && s.mons[k].hp > 0); }

    // ---------- a turn ----------
    step() {
      this.turn++;
      this.lastMove = 0;
      const mons = [this.act(0), this.act(1)];
      for (const m of mons) { const v = m.vol; v.hurt = 0; v.hurtBy = null; delete v.flinch; delete v.protect; delete v.endure; delete v.focusing; }
      const acts = [this.choose(0), this.choose(1)];
      const effect = (i) => (acts[i].move !== undefined ? this.data.moves[acts[i].move].effect : -1);
      for (const i of [0, 1]) if (effect(i) === 170) { mons[i].vol.focusing = true; this.say(`${this.name(mons[i])} is tightening its focus!`); }
      // Switches and items come first; Pursuit catches someone leaving.
      for (const i of [0, 1]) {
        if (acts[i].to === undefined) continue;
        if (effect(1 - i) === 128) {
          mons[i].vol.leaving = true;
          this.useMove(1 - i, acts[1 - i]);
          acts[1 - i] = { done: true };
          delete mons[i].vol.leaving;
        }
        if (mons[i].hp > 0) { this.say(i ? `${this.who[1]} withdrew ${mons[i].name}!` : `${mons[i].name}, come back!`); this.swap(i, acts[i].to); }
      }
      for (const i of [0, 1]) if (acts[i].item) this.useItem(i, acts[i].item, acts[i].slot);
      const order = this.order(acts);
      for (const i of order) {
        if (this.over()) break;
        if (acts[i].move === undefined || mons[i].hp <= 0 || this.act(i) !== mons[i]) continue;
        this.useMove(i, acts[i], order[0] === i && acts[1 - i].move !== undefined);
        this.berries();
      }
      if (!this.over()) this.endTurn();
      this.refill();
    }
    refill() {
      for (const i of [1, 0]) if (this.act(i).hp <= 0 && this.bench(i).length) { this.swap(i, this.nextMon(i)); this.act(i).vol.here = true; }
      // Spikes can knock out the one that just came in.
      if (!this.over() && [0, 1].some((i) => this.act(i).hp <= 0)) this.refill();
    }
    order(acts) {
      const prio = [0, 1].map((i) => (acts[i].move !== undefined ? this.data.moves[acts[i].move].prio : 0));
      if (prio[0] !== prio[1]) return prio[0] > prio[1] ? [0, 1] : [1, 0];
      const s = [0, 1].map((i) => (this.act(i).item === IT.QUICK_CLAW && this.chance(20) ? 1e6 : 0) + speedOf(this.act(i), this.field()));
      if (s[0] === s[1]) return this.rnd(2) ? [0, 1] : [1, 0];
      return s[0] > s[1] ? [0, 1] : [1, 0];
    }

    // ---------- hurting, healing, statuses, stages ----------
    hurt(mon, n, text) {
      n = Math.min(mon.hp, Math.max(1, n));
      mon.hp -= n;
      if (text) this.say(text);
      if (mon.hp <= 0) this.faint(mon);
      return n;
    }
    faint(mon) {
      mon.hp = 0;
      this.say(`${this.name(mon)} fainted!`);
      this.act(mon.mine ? 1 : 0).kos++;
    }
    heal(mon, n, text) {
      if (mon.hp <= 0 || mon.hp >= mon.max) return false;
      mon.hp = Math.min(mon.max, mon.hp + Math.max(1, n));
      if (text) this.say(text);
      return true;
    }
    canStatus(mon, s, by) {
      if (mon.hp <= 0 || mon.status || (mon.vol.sub && by !== mon) || (mon.side.safeguard && by !== mon)) return false;
      const a = mon.ability;
      if ((s === "psn" || s === "tox") && (hasType(mon, POISON) || hasType(mon, STEEL) || a === AB.IMMUNITY)) return false;
      if (s === "brn" && (hasType(mon, FIRE) || a === AB.WATER_VEIL)) return false;
      if (s === "frz" && (hasType(mon, ICE) || a === AB.MAGMA_ARMOR || this.weather() === "sun")) return false;
      if (s === "par" && a === AB.LIMBER) return false;
      return !(s === "slp" && (a === AB.INSOMNIA || a === AB.VITAL_SPIRIT || [0, 1].some((i) => this.act(i).vol.uproar)));
    }
    status(mon, s, by) {
      if (!this.canStatus(mon, s, by)) return false;
      mon.status = s;
      mon.tox = 0;
      if (s === "slp") mon.sleep = this.rnd(4) + 2;
      this.say(`${this.name(mon)} ${STATUS_TEXT[s]}!`);
      if (mon.ability === AB.SYNCHRONIZE && by && by !== mon && s !== "slp" && s !== "frz") this.status(by, s === "tox" ? "psn" : s, null);
      this.berries();
      return true;
    }
    confuse(mon) {
      if (mon.hp <= 0 || mon.vol.confused || mon.vol.sub || mon.ability === AB.OWN_TEMPO || mon.side.safeguard) return false;
      mon.vol.confused = this.rnd(4) + 2;
      this.say(`${this.name(mon)} became confused!`);
      return true;
    }
    love(mon, by) {
      if (!mon.gender || !by.gender || mon.gender === by.gender || mon.vol.love || mon.ability === AB.OBLIVIOUS) return false;
      mon.vol.love = true;
      this.say(`${this.name(mon)} fell in love!`);
      return true;
    }
    cureByAbility(mon) {
      const out = { [AB.LIMBER]: ["par"], [AB.IMMUNITY]: ["psn", "tox"], [AB.INSOMNIA]: ["slp"], [AB.VITAL_SPIRIT]: ["slp"], [AB.WATER_VEIL]: ["brn"], [AB.MAGMA_ARMOR]: ["frz"] }[mon.ability];
      if (out && out.includes(mon.status)) mon.status = "";
    }
    // Raise or lower a stat; by = who did it (drops you cause yourself can't be blocked).
    stage(mon, stat, n, by) {
      if (mon.hp <= 0) return false;
      if (n < 0 && by !== mon) {
        if (mon.side.mist || mon.vol.sub || mon.ability === AB.CLEAR_BODY || mon.ability === AB.WHITE_SMOKE) return false;
        if ((stat === ACC && mon.ability === AB.KEEN_EYE) || (stat === ATK && mon.ability === AB.HYPER_CUTTER)) return false;
      }
      const now = Math.max(-6, Math.min(6, mon.stages[stat] + n));
      if (now === mon.stages[stat]) return false;
      mon.stages[stat] = now;
      this.say(`${this.name(mon)}'s ${STAT_NAMES[stat]} ${Math.abs(n) > 1 ? "sharply " : ""}${n > 0 ? "rose" : "fell"}!`);
      if (n < 0 && mon.item === IT.WHITE_HERB) { mon.item = 0; mon.stages = mon.stages.map((x) => Math.max(0, x)); this.say(`${this.name(mon)}'s White Herb restored its stats!`); }
      return true;
    }
    berries() {
      for (const i of [0, 1]) {
        const m = this.act(i), it = m.item;
        if (!it || m.hp <= 0) continue;
        const eat = (text) => { this.sides[i].usedItem = it; m.item = 0; this.say(`${this.name(m)} ate its berry and ${text}!`); };
        if ((it === IT.ORAN || it === IT.SITRUS || (it >= 143 && it <= 147)) && m.hp <= m.max / 2) { this.heal(m, it === IT.ORAN ? 10 : it === IT.SITRUS ? 30 : floor(m.max / 8)); eat("got some HP back"); }
        else if (it === IT.LUM && (m.status || m.vol.confused)) { m.status = ""; delete m.vol.confused; eat("cured itself"); }
        else if (CURE_BERRY[it] && (m.status === CURE_BERRY[it] || (it === 135 && m.status === "tox"))) { m.status = ""; eat("cured itself"); }
        else if (it === IT.PERSIM && m.vol.confused) { delete m.vol.confused; eat("cured itself"); }
        else if (PINCH_BERRY[it] && m.hp <= m.max / 4) { eat("got stronger"); this.stage(m, PINCH_BERRY[it], 1, m); }
      }
    }
    // Cloud Nine and Air Lock switch the weather's effects off.
    weather() {
      return [0, 1].some((i) => { const m = this.act(i); return m.hp > 0 && (m.ability === AB.CLOUD_NINE || m.ability === AB.AIR_LOCK); }) ? "" : this.st.weather;
    }
    field() { const w = this.weather(); return w === this.st.weather ? this.st : { ...this.st, weather: w }; }

    // ---------- moves ----------
    // first: this one moves before the other this turn, so it can make it flinch.
    useMove(i, act, first) {
      const me = this.act(i), foe = this.act(1 - i), v = me.vol, id = act.move, mv = this.data.moves[id], who = this.name(me);
      const stop = (text) => { this.say(`${who} ${text}`); delete v.locked; delete v.charging; delete v.away; delete v.rollout; delete v.uproar; v.last = 0xffff; };
      if (v.recharge) { delete v.recharge; return this.say(`${who} must recharge!`); }
      if (me.ability === AB.TRUANT && (v.loaf = !v.loaf) === false) return this.say(`${who} is loafing around!`);
      if (me.status === "slp") {
        me.sleep -= me.ability === AB.EARLY_BIRD ? 2 : 1;
        if (me.sleep <= 0) { me.status = ""; this.say(`${who} woke up!`); }
        else if (mv.effect !== 92 && mv.effect !== 97) return stop("is fast asleep.");
      }
      if (me.status === "frz") {
        if (this.rnd(5) && mv.effect !== 125) return stop("is frozen solid!");
        me.status = ""; this.say(`${who} thawed out!`);
      }
      if (v.flinch) return stop("flinched!");
      if (v.taunt && !mv.power) return stop(`can't use ${mv.name} after the taunt!`);
      if (v.confused) {
        if (--v.confused <= 0) { delete v.confused; this.say(`${who} snapped out of its confusion!`); }
        else if (this.rnd(2)) {
          const n = floor(floor((staged(me.stats[ATK], me.stages[ATK]) * 40 * (floor((2 * me.level) / 5) + 2)) / Math.max(1, staged(me.stats[DEF], me.stages[DEF]))) / 50) + 2;
          stop("hurt itself in its confusion!");
          return this.hurt(me, roll(n, 100 - this.rnd(16)));
        }
      }
      if (me.status === "par" && !this.rnd(4)) return stop("is paralyzed! It can't move!");
      if (v.love && this.rnd(2)) return stop("is immobilized by love!");
      if (v.focusing && v.hurt) return stop("lost its focus and couldn't move!");

      if (act.slot >= 0) me.pp[act.slot] -= foe.hp > 0 && foe.ability === 46 && me.pp[act.slot] > 1 ? 2 : 1; // Pressure
      this.say(`${who} used ${mv.name}!`);
      if (me.item === IT.CHOICE_BAND && id !== STRUGGLE) v.choice = id;
      v.last = id;
      this.lastMove = id;
      delete v.bond;
      if (mv.effect !== 81) delete v.raging;
      if (mv.effect !== 117) delete v.rollout;
      if (mv.effect !== 119) delete v.fury;
      if (mv.effect !== 111 && mv.effect !== 116) delete v.shield;
      this.perform(i, id, me, foe, this.field(), first);
      if (mv.effect !== 174) delete v.charged;
    }
    fail() { this.say("But it failed!"); return false; }

    perform(i, id, me, foe, st, first) {
      const data = this.data, mv = data.moves[id], e = mv.effect, v = me.vol;
      if (e === 83) { // Metronome: any other move
        let pick;
        do pick = 1 + this.rnd(354); while (!data.moves[pick] || pick === STRUGGLE || [83, 89, 95, 97, 98, 111, 116, 144, 170, 172].includes(data.moves[pick].effect));
        this.say(`It became ${data.moves[pick].name}!`);
        return this.perform(i, pick, me, foe, st, first);
      }
      if (e === 97) { // Sleep Talk
        const can = me.moves.filter((m) => ![97, 26, 159, 170].includes(data.moves[m].effect) && !CHARGES.has(data.moves[m].effect));
        if (me.status !== "slp" || !can.length) return this.fail();
        return this.perform(i, can[this.rnd(can.length)], me, foe, st, first);
      }
      if (LEFT_OUT.has(e)) return this.fail();
      if (CHARGES.has(e) && !v.charging && !(e === 151 && st.weather === "sun")) {
        v.charging = id;
        if (e === 155) v.away = id === 91 ? "dig" : id === 291 ? "dive" : "fly";
        if (e === 145) this.stage(me, DEF, 1, me);
        this.say(e === 155 ? `${this.name(me)} is out of reach!` : `${this.name(me)} is getting ready!`);
        return true;
      }
      delete v.charging; delete v.away;

      foe.vol.landed = 0; // the last move that got through, which trainers look at when switching
      const damaging = mv.power || FIXED.has(e);
      if (damaging || STATUS_MOVE[e] || ON_FOE.has(e) || (STAGE_MOVE[e] && STAGE_MOVE[e][0][2])) {
        const boom = () => { if (e === 7) this.hurt(me, me.hp); return false; };
        if (foe.hp <= 0) return this.fail();
        if (foe.vol.protect && e !== 28) { this.say(`${this.name(foe)} protected itself!`); return boom(); }
        if (foe.vol.away && AWAY_HIT[e] !== foe.vol.away && !v.lockOn) { this.say(`${this.name(foe)} avoided the attack!`); return boom(); }
        const why = damaging || SOUND.has(id) || mv.type === ELECTRIC ? blocked(data, id, me, foe, st) : "";
        if (why) {
          this.show(why === "damp" && foe.ability !== AB.DAMP ? me : foe);
          if (why === "heal") this.heal(foe, floor(foe.max / 4));
          if (why === "fire") foe.vol.flashFire = true;
          this.say(`${this.name(foe)}'s ability made it useless!`);
          return false;
        }
        if (e === 38 && (foe.level > me.level || foe.ability === AB.STURDY)) return this.fail();
        const c = chanceToHit(data, id, me, foe, st);
        if (c < 1 && this.rnd(100) >= Math.round(c * 100)) {
          this.say(`${this.name(me)}'s attack missed!`);
          delete v.rollout; delete v.fury; delete v.locked;
          if (e === 45) this.hurt(me, Math.min(floor(foe.max / 2), floor(roll(baseDamage(data, id, me, foe, st, false), 100 - this.rnd(16)) / 2)), `${this.name(me)} kept going and crashed!`);
          return boom();
        }
      }
      const done = damaging ? this.attack(i, id, mv, me, foe, st, first) : this.support(i, id, mv, me, foe, st, first);
      if (done && this.act(1 - i) === foe) foe.vol.landed = id;
      return done;
    }

    attack(i, id, mv, me, foe, st, first) {
      const data = this.data, e = mv.effect, v = me.vol, mySide = this.sides[i], foeSide = this.sides[1 - i];
      if ((e === 8 && foe.status !== "slp") || (e === 92 && me.status !== "slp") || (e === 158 && v.old) || (e === 161 && !v.stock)) return this.fail();
      if (e === 148) { // Future Sight: lands two turns later, without types
        if (foeSide.future) return this.fail();
        const plain = [MYSTERY, MYSTERY];
        foeSide.future = { turns: 3, name: mv.name, dmg: baseDamage(data, id, { ...me, types: plain }, { ...foe, types: plain, ability: 0 }, st, false) };
        this.say(`${this.name(me)} foresaw an attack!`);
        return true;
      }
      if (e === 186 && (foeSide.reflect || foeSide.lightScreen)) { foeSide.reflect = foeSide.lightScreen = 0; this.say("The wall shattered!"); }
      if (e === 126) v.power = this.magnitude();
      if (e === 122) { // Present
        const r = this.rnd(256);
        if (r >= 204) { this.heal(foe, floor(foe.max / 4), `${this.name(foe)} had its HP restored.`); return true; }
        v.power = r < 102 ? 40 : r < 178 ? 80 : 120;
      }
      const hits = e === 29 ? [2, 2, 2, 3, 3, 3, 4, 5][this.rnd(8)] : HITS[e] || 1;
      let total = 0, landed = 0, hitSub = false, crit = false;
      for (let k = 0; k < hits && foe.hp > 0 && me.hp > 0; k++) {
        if (e === 104) { if (k && !this.chance(mv.acc)) break; v.power = 10 * (k + 1); }
        const fixed = fixedDamage(data, id, me, foe);
        let dmg;
        crit = !fixed && this.crit(me, foe, e);
        if (e === 89 || e === 144) { // Counter, Mirror Coat
          const by = v.hurtBy;
          if (!by || (e === 89) !== by.phys || typeMod(data, mv.type, foe) === 0) return this.fail();
          dmg = by.dmg * 2;
        } else if (fixed) dmg = fixed[0] + (fixed[1] > fixed[0] ? this.rnd(fixed[1] - fixed[0] + 1) : 0);
        else dmg = baseDamage(data, id, me, foe, st, crit);
        if (!fixed && e !== 161) dmg = roll(dmg, 100 - this.rnd(16));
        if (dmg <= 0) {
          delete v.power;
          this.say(e === 189 ? "But it failed!" : `It doesn't affect ${this.name(foe)}...`);
          if (e === 7) this.hurt(me, me.hp);
          return false;
        }
        landed++;
        hitSub = !!foe.vol.sub;
        if (hitSub) {
          total += Math.min(foe.vol.sub, dmg);
          foe.vol.sub -= dmg;
          if (foe.vol.sub <= 0) { delete foe.vol.sub; this.say(`${this.name(foe)}'s substitute faded!`); } else this.say("The substitute took the hit!");
          continue;
        }
        if (dmg >= foe.hp && (foe.vol.endure || e === 101 || (foe.item === IT.FOCUS_BAND && this.chance(10)))) {
          dmg = foe.hp - 1;
          if (e !== 101) this.say(`${this.name(foe)} hung on!`);
        }
        dmg = Math.min(dmg, foe.hp);
        foe.hp -= dmg;
        total += dmg;
        me.dealt += dmg / foe.max;
        foe.vol.hurt += dmg;
        foe.vol.hurtBy = { dmg, phys: e === 135 || isPhysical(moveFacts(data, id, me, foe, st).type) }; // Hidden Power always counts for Counter
        if (foe.vol.raging && dmg) this.stage(foe, ATK, 1, foe);
        this.onContact(mv, me, foe);
      }
      const { type } = moveFacts(data, id, me, foe, st);
      delete v.power;
      if (this.log && total && !hitSub) {
        const m = FIXED.has(e) || id === STRUGGLE ? 1 : typeMod(data, type, foe);
        this.say(`${crit ? "A critical hit! " : ""}${m > 1 ? "It's super effective! " : m > 0 && m < 1 ? "It's not very effective... " : ""}${this.name(foe)} lost ${total} HP${landed > 1 ? ` in ${landed} hits` : ""}.`);
      }
      if (foe.hp > 0 && foe.status === "frz" && mv.type === FIRE && !hitSub) { foe.status = ""; this.say(`${this.name(foe)} thawed out!`); }
      // What the user gets back or pays
      if (e === 3 || (e === 8 && total)) {
        const n = Math.max(1, floor(total / 2));
        if (foe.ability === AB.LIQUID_OOZE && e === 3) this.hurt(me, n, `${this.name(me)} sucked up the liquid ooze!`); else this.heal(me, n);
      }
      if ((e === 48 || e === 198) && me.hp > 0 && (me.ability !== AB.ROCK_HEAD || id === STRUGGLE)) this.hurt(me, floor(total / (e === 48 ? 4 : 3)), `${this.name(me)} is hit with recoil!`);
      if (me.item === IT.SHELL_BELL && total) this.heal(me, floor(total / 8));
      if (e === 7 && me.hp > 0) this.hurt(me, me.hp);
      if (e === 80) v.recharge = true;
      if (e === 27) { if (!v.locked) v.locked = { id, turns: this.rnd(2) + 2 }; if (--v.locked.turns <= 0) { delete v.locked; this.confuse(me); } } // Thrash
      if (e === 117) { v.rollout = (v.rollout || 0) + 1; v.locked = { id, turns: 9 }; if (v.rollout >= 5) { delete v.rollout; delete v.locked; } }
      if (e === 119) v.fury = (v.fury || 0) + 1;
      if (e === 159) { if (!v.locked) v.locked = { id, turns: this.rnd(4) + 2 }; v.uproar = true; if (--v.locked.turns <= 0) { delete v.locked; delete v.uproar; } }
      if (e === 81) v.raging = true;
      if (e === 161) delete v.stock;
      if (e === 182) { this.stage(me, ATK, -1, me); this.stage(me, DEF, -1, me); }
      if (e === 204) this.stage(me, SPA, -2, me);
      if (e === 129) { mySide.spikes = 0; delete v.seeded; delete v.trap; }
      if (foe.hp <= 0) {
        this.faint(foe);
        if (foe.vol.bond && me.hp > 0) this.hurt(me, me.hp, `${this.name(foe)} took its attacker down with it!`);
      } else if (!hitSub) this.sideEffects(mv, me, foe, first);
      return true;
    }

    magnitude() {
      const r = this.rnd(100), k = [5, 15, 35, 65, 85, 95, 100].findIndex((x) => r < x);
      this.say(`Magnitude ${k + 4}!`);
      return [10, 30, 50, 70, 90, 110, 150][k];
    }
    crit(me, foe, e) {
      if (foe.ability === AB.BATTLE_ARMOR || foe.ability === AB.SHELL_ARMOR) return false;
      const c = (me.vol.focus ? 2 : 0) + (e === 43 || e === 75 || e === 200 || e === 209 ? 1 : 0) + (me.item === IT.SCOPE_LENS ? 1 : 0)
        + ((me.item === IT.LUCKY_PUNCH && me.species === 113) || (me.item === IT.STICK && me.species === 83) ? 2 : 0);
      return this.rnd(CRIT[Math.min(4, c)]) === 0;
    }
    onContact(mv, me, foe) {
      if (!(mv.flags & 1) || me.hp <= 0) return;
      const status = { [AB.STATIC]: "par", [AB.FLAME_BODY]: "brn", [AB.POISON_POINT]: "psn" }[foe.ability];
      if (status) { if (!this.rnd(3) && this.status(me, status, foe)) this.show(foe); }
      else if (foe.ability === AB.EFFECT_SPORE) { if (this.chance(10)) this.status(me, ["slp", "psn", "par"][this.rnd(3)], foe); }
      else if (foe.ability === AB.ROUGH_SKIN) { this.show(foe); this.hurt(me, floor(me.max / 16), `${this.name(me)} was hurt by Rough Skin!`); }
      else if (foe.ability === AB.CUTE_CHARM) { if (!this.rnd(3)) this.love(me, foe); }
    }
    // The second effect of a move that hit.
    sideEffects(mv, me, foe, first) {
      const e = mv.effect, dust = foe.ability === AB.SHIELD_DUST, odds = (mv.chance || (e === 202 ? 30 : 0)) * (me.ability === AB.SERENE_GRACE ? 2 : 1);
      if (e === 42 && !foe.vol.trap) { foe.vol.trap = this.rnd(4) + 3; this.say(`${this.name(foe)} was trapped!`); }
      if (HIT_STAGE[e]) { const [s, n, target] = HIT_STAGE[e]; if (!(target && dust) && this.chance(odds)) this.stage(target ? foe : me, s, n, me); }
      if (e === 140 && this.chance(odds)) for (const s of [ATK, DEF, SPE, SPA, SPD]) this.stage(me, s, 1, me);
      if (!dust) {
        const status = HIT_STATUS[e] || (e === 36 ? ["brn", "frz", "par"][this.rnd(3)] : e === 197 ? "par" : "");
        if (status && this.chance(odds)) this.status(foe, status, me);
        if (e === 76 && this.chance(odds)) this.confuse(foe);
        if (first && foe.ability !== AB.INNER_FOCUS) {
          if (FLINCH.has(e) ? this.chance(e === 158 ? 100 : odds) : me.item === IT.KINGS_ROCK && mv.flags & 32 && this.chance(10)) foe.vol.flinch = true;
        }
      }
      if (e === 171 && foe.status === "par") foe.status = "";
      if (e === 188 && foe.item && foe.ability !== AB.STICKY_HOLD) { foe.item = 0; this.say(`${this.name(foe)}'s item was knocked off!`); }
      if (e === 105 && foe.item && !me.item && foe.ability !== AB.STICKY_HOLD) { me.item = foe.item; foe.item = 0; this.say(`${this.name(me)} stole its item!`); }
    }

    support(i, id, mv, me, foe, st, first) {
      const e = mv.effect, v = me.vol, mySide = this.sides[i], foeSide = this.sides[1 - i], who = this.name(me), them = this.name(foe);
      const done = (text) => { if (text) this.say(text); return true; };
      const shield = (key, text) => { if (mySide[key]) return this.fail(); mySide[key] = 5; return done(text); };
      if (e !== 28 && this.useless(id, me, foe)) return this.fail();
      if (STAGE_MOVE[e]) {
        if (e === 108) v.minimized = true;
        if (e === 156) v.curl = true;
        let any = false;
        for (const [s, n, target] of STAGE_MOVE[e]) any = this.stage(target ? foe : me, s, n, me) || any;
        return any || this.fail();
      }
      if (STATUS_MOVE[e]) return this.status(foe, STATUS_MOVE[e], me) || this.fail();
      switch (e) {
        case 25: for (const s of this.sides) s.mons[s.at].stages = NO_STAGES.slice(); return done("All stat changes were removed!");
        case 28: { // Roar, Whirlwind
          const b = this.bench(1 - i);
          if (!b.length || foe.ability === AB.SUCTION_CUPS || foe.vol.ingrain) return this.fail();
          this.swap(1 - i, b[this.rnd(b.length)]);
          return true;
        }
        case 32: case 157: return this.heal(me, floor(me.max / 2), `${who} regained health!`) || this.fail();
        case 132: case 133: case 134: return this.heal(me, floor(!st.weather ? me.max / 2 : st.weather === "sun" ? (me.max * 20) / 30 : me.max / 4), `${who} regained health!`) || this.fail();
        case 35: return shield("lightScreen", "Light Screen raised the team's Sp. Def!");
        case 65: return shield("reflect", "Reflect raised the team's Defense!");
        case 124: return shield("safeguard", "The team is covered by a veil!");
        case 46: return shield("mist", "The team is shrouded in mist!");
        case 37:
          if (me.ability === AB.INSOMNIA || me.ability === AB.VITAL_SPIRIT || me.status === "slp") return this.fail();
          me.status = "slp"; me.sleep = 3; me.hp = me.max; this.say(`${who} slept and became healthy!`); this.berries(); return true;
        case 47: v.focus = true; return done(`${who} is getting pumped!`);
        case 49: case 199: return this.confuse(foe) || this.fail();
        case 118: case 166: { const a = this.stage(foe, e === 118 ? ATK : SPA, e === 118 ? 2 : 1, foe), b = this.confuse(foe); return a || b || this.fail(); }
        case 57: { // Transform
          if (foe.vol.sub) return this.fail();
          me.asWas = { moves: me.moves, pp: me.pp, stats: me.stats, species: me.species, weight: me.weight };
          Object.assign(me, { moves: foe.moves.slice(), pp: foe.moves.map(() => 5), stats: foe.stats.map((x, k) => (k ? x : me.max)), species: foe.species, weight: foe.weight, types: foe.types.slice(), ability: foe.ability, stages: foe.stages.slice() });
          return done(`${who} transformed into ${foe.name}!`);
        }
        case 79: { const n = floor(me.max / 4); me.hp -= n; v.sub = n; delete v.trap; return done(`${who} made a substitute!`); }
        case 84: foe.vol.seeded = true; return done(`${them} was seeded!`);
        case 90: foe.vol.encore = { id: foe.vol.last, turns: this.rnd(4) + 3 }; return done(`${them} got an encore!`);
        case 91: { if (foe.vol.sub) return this.fail(); const n = floor((me.hp + foe.hp) / 2); me.hp = Math.min(me.max, n); foe.hp = Math.min(foe.max, n); return done("The battlers shared their pain!"); }
        case 94: v.lockOn = 2; return done(`${who} took aim!`);
        case 98: v.bond = true; return done(`${who} is trying to take its foe with it!`);
        case 102: for (const m of mySide.mons) m.status = ""; return done("The team's status problems were cured!");
        case 106: foe.vol.meanLook = true; return done(`${them} can't escape now!`);
        case 107: foe.vol.nightmare = true; return done(`${them} fell into a nightmare!`);
        case 109:
          if (hasType(me, GHOST)) { if (foe.vol.curse) return this.fail(); foe.vol.curse = true; this.hurt(me, floor(me.max / 2), `${who} cut its own HP and laid a curse!`); return true; }
          { const a = this.stage(me, SPE, -1, me), b = this.stage(me, ATK, 1, me), c = this.stage(me, DEF, 1, me); return a || b || c || this.fail(); }
        case 111: case 116: // Protect, Detect, Endure: less likely each time in a row
          if (!first || this.rnd(1 << Math.min(3, v.shield || 0))) { delete v.shield; return this.fail(); }
          v.shield = (v.shield || 0) + 1;
          v[e === 111 ? "protect" : "endure"] = true;
          return done(e === 111 ? `${who} protected itself!` : `${who} braced itself!`);
        case 112: foeSide.spikes++; return done("Spikes were scattered on the ground!");
        case 113: foe.vol.foresight = true; return done(`${them} was identified!`);
        case 114: for (const s of this.sides) { const m = s.mons[s.at]; if (!m.vol.perish && m.ability !== AB.SOUNDPROOF) m.vol.perish = 4; } return done("Both will faint in three turns!");
        case 115: case 136: case 137: case 164: {
          const w = WEATHER_MOVE[e];
          this.st.weather = w; this.st.turns = 5;
          return done({ sand: "A sandstorm brewed!", rain: "It started to rain!", sun: "The sunlight got bright!", hail: "It started to hail!" }[w]);
        }
        case 120: return this.love(foe, me) || this.fail();
        case 127: this.swap(i, this.nextMon(i), true); return true;
        case 142: me.hp -= floor(me.max / 2); me.stages[ATK] = 6; return done(`${who} cut its own HP and maximized its Attack!`);
        case 160: v.stock = (v.stock || 0) + 1; return done(`${who} stockpiled ${v.stock}!`);
        case 162: { const n = v.stock; delete v.stock; return this.heal(me, floor(me.max / [0, 4, 2, 1][n]), `${who} regained health!`); }
        case 165: foe.vol.torment = true; return done(`${them} was subjected to torment!`);
        case 168: this.stage(foe, ATK, -2, me); this.stage(foe, SPA, -2, me); this.hurt(me, me.hp); return true;
        case 174: v.charged = true; return done(`${who} began charging power!`);
        case 175: foe.vol.taunt = 2; return done(`${them} fell for the taunt!`);
        case 179: if (mySide.wish) return this.fail(); mySide.wish = 2; return done(`${who} made a wish!`);
        case 181: v.ingrain = true; return done(`${who} planted its roots!`);
        case 187: foe.vol.yawn = 2; return done(`${them} grew drowsy!`);
        case 193: me.status = ""; return done(`${who}'s status returned to normal!`);
        case 201: v.mudSport = true; return done("Electricity's power was weakened!");
        case 210: v.waterSport = true; return done("Fire's power was weakened!");
      }
      return this.fail();
    }

    endTurn() {
      for (const s of this.sides) { this.wallsEnd(s); this.wishEnds(s); }
      this.weatherEnds();
      const w = this.weather(), order = speedOf(this.act(0), this.st) >= speedOf(this.act(1), this.st) ? [0, 1] : [1, 0];
      for (const i of order) this.weatherHurts(i, w);
      for (const i of order) this.monEnds(i, w);
      for (const i of [0, 1]) this.futureEnds(i);
      this.berries();
      for (const i of [0, 1]) { const v = this.act(i).vol; v.old = v.here; v.here = true; }
    }
    wallsEnd(s) { for (const k of ["reflect", "lightScreen", "safeguard", "mist"]) if (s[k]) s[k]--; }
    wishEnds(s) {
      if (s.wish && --s.wish === 0) { const m = s.mons[s.at]; this.heal(m, floor(m.max / 2), `${this.name(m)}'s wish came true!`); }
    }
    weatherEnds() {
      if (this.st.weather && --this.st.turns <= 0) { this.st.weather = ""; this.say("The weather cleared up."); }
    }
    weatherHurts(i, w) {
      const m = this.act(i);
      if ((w !== "sand" && w !== "hail") || m.hp <= 0 || m.vol.away === "dig" || m.vol.away === "dive") return;
      const safe = w === "hail" ? hasType(m, ICE) : hasType(m, ROCK) || hasType(m, GROUND) || hasType(m, STEEL) || m.ability === AB.SAND_VEIL;
      if (!safe) this.hurt(m, floor(m.max / 16), `${this.name(m)} is buffeted by the ${w === "hail" ? "hail" : "sandstorm"}!`);
    }
    // Everything that heals, hurts or wears off on one Pokémon at the end of a turn.
    monEnds(i, w) {
      const m = this.act(i), v = m.vol, foe = this.act(1 - i), name = this.name(m), part = (n) => floor(m.max / n);
      if (m.hp <= 0) return;
      const steps = [
        () => v.ingrain && this.heal(m, part(16), `${name} absorbed nutrients with its roots!`),
        () => m.ability === AB.RAIN_DISH && w === "rain" && this.heal(m, part(16), `${name} was healed by the rain!`),
        () => { if (m.ability === AB.SHED_SKIN && m.status && !this.rnd(3)) { m.status = ""; this.say(`${name} shed its skin!`); } },
        () => m.ability === AB.SPEED_BOOST && v.here && this.stage(m, SPE, 1, m),
        () => m.item === IT.LEFTOVERS && this.heal(m, part(16), `${name} ate some Leftovers.`),
        () => {
          if (!v.seeded || foe.hp <= 0) return;
          const n = this.hurt(m, part(8), `${name}'s health is sapped by Leech Seed!`);
          if (m.ability === AB.LIQUID_OOZE) this.hurt(foe, n); else this.heal(foe, n);
        },
        () => m.status === "psn" && this.hurt(m, part(8), `${name} is hurt by poison!`),
        () => m.status === "tox" && this.hurt(m, Math.max(1, part(16)) * (m.tox = Math.min(15, m.tox + 1)), `${name} is hurt by poison!`),
        () => m.status === "brn" && this.hurt(m, part(8), `${name} is hurt by its burn!`),
        () => { if (v.nightmare) { if (m.status === "slp") this.hurt(m, part(4), `${name} is locked in a nightmare!`); else delete v.nightmare; } },
        () => v.curse && this.hurt(m, part(4), `${name} is hurt by the curse!`),
        () => { if (v.trap) { if (--v.trap <= 0) delete v.trap; else this.hurt(m, part(16), `${name} is hurt by the trap!`); } },
        () => { if (v.yawn && --v.yawn <= 0) { delete v.yawn; this.status(m, "slp", null); } },
        () => { if (v.perish && --v.perish <= 0) this.hurt(m, m.hp, `${name}'s time ran out!`); },
      ];
      for (const s of steps) { s(); if (m.hp <= 0) break; }
      if (v.taunt && --v.taunt <= 0) delete v.taunt;
      if (v.encore && --v.encore.turns <= 0) delete v.encore;
      if (v.lockOn && --v.lockOn <= 0) delete v.lockOn;
    }
    futureEnds(i) {
      const s = this.sides[i], m = this.act(i), f = s.future;
      if (f && --f.turns <= 0) { s.future = null; if (m.hp > 0) this.hurt(m, roll(f.dmg, 100 - this.rnd(16)), `${this.name(m)} took the ${f.name} attack!`); }
    }

    useItem(i, item, slot) {
      const side = this.sides[i], mon = this.act(i);
      side.items[slot] = 0; // the empty spot still counts when it decides on the next one
      this.say(`${this.who[i]} used ${HEAL_ITEM[item] ? "a healing item" : "an item"} on ${mon.name}!`);
      if (HEAL_ITEM[item]) this.heal(mon, HEAL_ITEM[item]);
      if (X_ITEM[item]) this.stage(mon, X_ITEM[item], 1, mon);
      else if (item === 73) side.mist = 5; // Guard Spec.
      else if (item === 74) mon.vol.focus = true; // Dire Hit
      else if (item === 19 || !HEAL_ITEM[item]) { mon.status = ""; delete mon.vol.confused; }
    }

    // ---------- choosing ----------
    // Moves a Pokémon may pick: [{move, slot}], or the one it is locked into (slot -1).
    options(i) {
      const m = this.act(i), v = m.vol, d = this.data;
      const forced = v.recharge ? v.last : v.charging || (v.locked && v.locked.id);
      if (forced) return [{ move: forced, slot: -1, forced: true }];
      let out = m.moves.map((move, slot) => ({ move, slot })).filter((o) => m.pp[o.slot] > 0);
      if (v.encore) { const same = out.filter((o) => o.move === v.encore.id); if (same.length) out = same; }
      if (v.choice && m.item === IT.CHOICE_BAND) out = out.filter((o) => o.move === v.choice);
      if (v.taunt) out = out.filter((o) => d.moves[o.move].power);
      if (v.torment) out = out.filter((o) => o.move !== v.last);
      return out.length ? out : [{ move: STRUGGLE, slot: -1 }];
    }
    choose(i) { return i ? TrainerAI.choose(this) : this.playerChoice(); }

    // Whether a move can't do anything right now (the game's "bad move" check).
    useless(id, me, foe) {
      const mv = this.data.moves[id], e = mv.effect, st = this.field(), v = me.vol, side = me.side, fv = foe.vol;
      if (LEFT_OUT.has(e) || e === 85 || e === 153) return true;
      const others = (s, m) => s.mons.some((x) => x !== m && x.hp > 0);
      if (mv.power || (FIXED.has(e) && e !== 89 && e !== 144)) {
        if ((e === 8 && foe.status !== "slp") || (e === 92 && me.status !== "slp") || (e === 158 && v.old) || (e === 161 && !v.stock) || (e === 148 && foe.side.future)) return true;
        if (e === 101 && foe.hp <= 1) return true; // False Swipe always leaves 1 HP
        if (blocked(this.data, id, me, foe, st)) return true;
        const fixed = fixedDamage(this.data, id, me, foe);
        return fixed ? fixed[1] <= 0 : baseDamage(this.data, id, me, foe, st, false) <= 0;
      }
      if (STAGE_MOVE[e]) return STAGE_MOVE[e].every(([s, n, target]) => {
        const m = target ? foe : me, a = m.ability;
        if (target && (m.vol.sub || m.side.mist || a === AB.CLEAR_BODY || a === AB.WHITE_SMOKE || (s === ATK && a === AB.HYPER_CUTTER) || (s === ACC && a === AB.KEEN_EYE))) return true;
        if (target && SOUND.has(id) && a === AB.SOUNDPROOF) return true;
        return n > 0 ? m.stages[s] >= 6 : m.stages[s] <= -6;
      });
      if (STATUS_MOVE[e]) return !this.canStatus(foe, STATUS_MOVE[e], me) || (e === 67 && mv.type === ELECTRIC && typeMod(this.data, ELECTRIC, foe) === 0) || (SOUND.has(id) && foe.ability === AB.SOUNDPROOF);
      switch (e) {
        case 32: case 37: case 132: case 133: case 134: case 157: return me.hp >= me.max;
        case 35: return !!side.lightScreen;
        case 65: return !!side.reflect;
        case 124: return !!side.safeguard;
        case 46: return !!side.mist;
        case 47: return !!v.focus;
        case 49: case 199: return !!(fv.confused || fv.sub || foe.ability === AB.OWN_TEMPO || foe.side.safeguard);
        case 79: return !!v.sub || me.hp <= floor(me.max / 4) || me.max < 4;
        case 84: return !!(fv.seeded || fv.sub || hasType(foe, GRASS));
        case 28: return !others(foe.side, foe);
        case 90: return !!fv.encore || !this.data.moves[fv.last];
        case 97: return me.status !== "slp";
        case 102: return !side.mons.some((m) => m.status);
        case 106: return !!fv.meanLook;
        case 107: return foe.status !== "slp" || !!fv.nightmare;
        case 112: return foe.side.spikes >= 3 || !others(foe.side, foe);
        case 113: return !!fv.foresight || !(hasType(foe, GHOST) || foe.stages[EVA] > 0);
        case 114: return !!fv.perish;
        case 115: case 136: case 137: case 164: return this.st.weather === WEATHER_MOVE[e];
        case 120: return !!fv.love || !me.gender || !foe.gender || me.gender === foe.gender || foe.ability === AB.OBLIVIOUS;
        case 127: return !others(side, me);
        case 142: return me.hp <= me.max / 2 || me.stages[ATK] >= 6;
        case 160: return (v.stock || 0) >= 3;
        case 162: return !v.stock || me.hp >= me.max;
        case 165: return !!fv.torment;
        case 175: return !!fv.taunt;
        case 181: return !!v.ingrain;
        case 187: return !!fv.yawn || !this.canStatus(foe, "slp", me);
        case 193: return !["brn", "psn", "tox", "par"].includes(me.status);
      }
      return false;
    }

    // You: the best expected move, a finishing blow when there is one, status moves when there
    // is time, and a switch when the matchup is bad. No items from the bag.
    playerChoice() {
      const me = this.act(0), foe = this.act(1), data = this.data, st = this.field(), side = this.sides[0];
      const opts = this.options(0), eff = (o) => data.moves[o.move].effect;
      if (opts[0].forced) return opts[0];
      const mine = opts.map((o) => ({ ...o, dmg: this.useless(o.move, me, foe) ? 0 : expected(data, o.move, me, foe, st), hit: chanceToHit(data, o.move, me, foe, st) }));
      const threat = this.threat(foe, me, st), quicker = speedOf(me, st) > speedOf(foe, st);
      const best = mine.reduce((a, b) => (b.dmg > a.dmg ? b : a));
      const least = (o) => { const f = fixedDamage(data, o.move, me, foe); return f ? f[0] : roll(baseDamage(data, o.move, me, foe, st, false), 85); };
      const kills = mine.filter((o) => o.dmg > 0 && eff(o) !== 7 && eff(o) !== 101 && !CHARGES.has(eff(o)) && eff(o) !== 148 && least(o) >= foe.hp);
      if (kills.length) {
        const fast = !quicker && threat >= me.hp ? kills.filter((o) => data.moves[o.move].prio > 0) : [];
        return (fast.length ? fast : kills).reduce((a, b) => (b.hit > a.hit ? b : a));
      }
      const myTurns = best.dmg ? Math.ceil(foe.hp / best.dmg) : 99, foeTurns = threat ? Math.ceil(me.hp / threat) : 99;
      const bench = this.bench(0);
      if (bench.length && this.canSwitch(0) && this.turn - side.switched > 2 && (myTurns > foeTurns - (quicker ? 0 : 1) || me.vol.perish === 1)) {
        // Worth it when someone else can take the hit on the way in and then wins the race.
        const race = (m, taken) => { const out = this.threat(m, foe, st), hit = this.threat(foe, m, st); return out ? ((m.hp - taken * hit) / Math.max(1, hit)) / (foe.hp / out) : 0; };
        let to = null, top = Math.max(1.2, race(me, 0) * 1.6);
        for (const k of bench) { const m = side.mons[k], score = this.threat(foe, m, st) * 2 < m.hp ? race(m, 1) : 0; if (score > top) { top = score; to = k; } }
        if (to !== null) { side.switched = this.turn; return { to }; }
      }
      if (foeTurns >= 3 && myTurns >= 3 && fine(me) >= 0.5) {
        const can = mine.filter((o) => !data.moves[o.move].power && !FIXED.has(eff(o)) && !this.useless(o.move, me, foe));
        const helps = (o) => { const stat = STAGE_MOVE[eff(o)][0][0]; return me.stages[stat] < 2 && me.moves.some((m) => data.moves[m].power && isPhysical(data.moves[m].type) === (stat === ATK)); };
        const pick = can.find((o) => eff(o) === 1 && o.hit >= 0.55) || can.find((o) => eff(o) === 167 && foe.stats[ATK] > foe.stats[SPA])
          || can.find((o) => eff(o) === 67 && !quicker && o.hit >= 0.7) || can.find((o) => (eff(o) === 33 || eff(o) === 84) && myTurns >= 5)
          || can.find((o) => foeTurns >= 4 && [10, 50, 53, 208, 211, 212].includes(eff(o)) && helps(o));
        if (pick) return pick;
      }
      const heal = mine.find((o) => HEALS.has(eff(o)));
      if (heal && fine(me) < 0.5 && threat < me.max * 0.45 && foeTurns <= 2) return heal;
      if (best.dmg > 0) {
        if (eff(best) === 7 && fine(me) > 0.35) { // don't blow up a healthy Pokémon
          const other = mine.filter((o) => o !== best && o.dmg > 0).sort((a, b) => b.dmg - a.dmg)[0];
          if (other) return other;
        }
        return best;
      }
      return mine.find((o) => !this.useless(o.move, me, foe)) || mine[this.rnd(mine.length)];
    }
    // The most damage one Pokémon can expect to do to another in a turn.
    threat(a, b, st) {
      let top = 0;
      for (let k = 0; k < a.moves.length; k++) if (a.pp[k] > 0) top = Math.max(top, expected(this.data, a.moves[k], a, b, st));
      return top;
    }
    // Who comes in after a knockout.
    nextMon(i) {
      const side = this.sides[i], bench = this.bench(i), foe = this.act(1 - i), st = this.field(), data = this.data;
      if (bench.length === 1) return bench[0];
      if (i) return TrainerAI.next(this);
      const top = (score) => bench.reduce((a, b) => (score(b) > score(a) ? b : a));
      return top((k) => {
        const m = side.mons[k];
        return Math.min(1, this.threat(m, foe, st) / Math.max(1, foe.hp)) - Math.min(2, this.threat(foe, m, st) / m.hp) * (speedOf(m, st) > speedOf(foe, st) ? 0.6 : 1);
      });
    }
  }

  // ---------- many battles ----------
  // The battle against a trainer, one on one or two on two like in the game.
  function fight(data, mine, theirs, opts) {
    const Kind = theirs.double ? BT.DoubleBattle : Battle;
    return new Kind(data, [mine, theirs.mons], { ...opts, ai: theirs.ai, items: theirs.items });
  }
  function winRate(data, mine, theirs, { n = 1000, seed = 1, badges = 0 } = {}) {
    const out = { n, wins: 0, left: 0, turns: 0, drawn: 0, safe: 0, mons: mine.map(() => ({ alive: 0, kos: 0, dealt: 0 })) };
    for (let k = 0; k < n; k++) {
      const b = fight(data, mine, theirs, { seed: (seed + k * 7919) >>> 0, badges });
      const r = b.run();
      out.wins += r.win;
      out.turns += r.turns;
      out.drawn += r.drawn ? 1 : 0;
      if (r.win) out.left += r.left[0];
      out.safe += r.win && b.sides[0].mons.every((m) => m.hp > 0) ? 1 : 0; // won without losing anyone
      b.sides[0].mons.forEach((m, i) => { out.mons[i].alive += m.hp > 0 ? 1 : 0; out.mons[i].kos += m.kos; out.mons[i].dealt += m.dealt; });
    }
    out.left = out.wins ? out.left / out.wins : 0;
    out.turns /= n;
    for (const m of out.mons) { m.alive /= n; m.kos /= n; m.dealt /= n; }
    return out;
  }
  function replay(data, mine, theirs, { seed = 1, badges = 0, names } = {}) {
    const b = fight(data, mine, theirs, { seed, badges, log: true, names });
    const r = b.run();
    return { ...r, log: b.log };
  }

  // The most dramatic of n wins: the closest one, with the least HP left and the most of yours down.
  // {seed, tries, wins, rank} and the replay of that battle, to tell as a story.
  function dramatic(data, mine, theirs, { n = 300, seed = 1, badges = 0, names } = {}) {
    let best = null, wins = 0;
    for (let k = 0; k < n; k++) {
      const s = (seed + k * 7919) >>> 0;
      const b = fight(data, mine, theirs, { seed: s, badges });
      const r = b.run();
      if (!r.win) continue;
      wins++;
      const ms = b.sides[0].mons, hp = ms.reduce((a, m) => a + Math.max(0, m.hp), 0) / ms.reduce((a, m) => a + m.max, 0);
      const score = (1 - hp) + (ms.length - r.left[0]) / ms.length + Math.min(r.turns, 20) / 100;
      if (!best || score > best.score) best = { seed: s, score, hp };
    }
    if (!best) return null;
    return { ...replay(data, mine, theirs, { seed: best.seed, badges, names }), tries: n, wins, hpLeft: best.hp };
  }

  // The level the whole team would need to win most battles against a trainer, moves unchanged; null = not even at 100.
  function levelFor(data, mine, theirs, { badges = 0, wins = 0.7, n = 60 } = {}) {
    const good = (level) => winRate(data, mine.map((m) => ({ ...m, level })), theirs, { n, badges }).wins >= wins * n;
    if (!good(100)) return null;
    let lo = 2, hi = 100;
    while (lo < hi) { const mid = (lo + hi) >> 1; if (good(mid)) hi = mid; else lo = mid + 1; }
    return hi;
  }

  // For ai.js and double.js
  const parts = { AB, CHARGES, FIXED, NO_STAGES, STEEL, ELECTRIC, hasType, fine, fixedDamage, moveBase, typeStep, speedOf };
  return { parts, fight, levelFor, NATURES, LEFT_OUT, Battle, makeMon, baseDamage, roll, damageRange, expected, chanceToHit, speedOf, typeMod, winRate, replay, dramatic };
})();

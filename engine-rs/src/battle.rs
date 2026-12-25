//! The battle engine: a line-by-line port of frontend/js/sim/battle.js. Every random number is drawn
//! in the same order as there, so a seed gives the same battle in both. Logging is left out.

use crate::ai;
use crate::data::{Data, Move};
use serde::Deserialize;

pub const HP: usize = 0;
pub const ATK: usize = 1;
pub const DEF: usize = 2;
pub const SPE: usize = 3;
pub const SPA: usize = 4;
pub const SPD: usize = 5;
pub const ACC: usize = 6;
pub const EVA: usize = 7;

pub const NORMAL: i64 = 0;
pub const FLYING: i64 = 2;
pub const POISON: i64 = 3;
pub const GROUND: i64 = 4;
pub const ROCK: i64 = 5;
pub const BUG: i64 = 6;
pub const GHOST: i64 = 7;
pub const STEEL: i64 = 8;
pub const MYSTERY: i64 = 9;
pub const FIRE: i64 = 10;
pub const WATER: i64 = 11;
pub const GRASS: i64 = 12;
pub const ELECTRIC: i64 = 13;
pub const ICE: i64 = 15;

const STAGE: [(i64, i64); 13] = [(10, 40), (10, 35), (10, 30), (10, 25), (10, 20), (10, 15), (10, 10), (15, 10), (20, 10), (25, 10), (30, 10), (35, 10), (40, 10)];
const ACC_STAGE: [(i64, i64); 13] = [(33, 100), (36, 100), (43, 100), (50, 100), (60, 100), (75, 100), (1, 1), (133, 100), (166, 100), (2, 1), (233, 100), (133, 50), (3, 1)];
const CRIT: [u32; 5] = [16, 8, 4, 3, 2];

pub mod ab {
    pub const DRIZZLE: i64 = 2;
    pub const SPEED_BOOST: i64 = 3;
    pub const BATTLE_ARMOR: i64 = 4;
    pub const STURDY: i64 = 5;
    pub const DAMP: i64 = 6;
    pub const LIMBER: i64 = 7;
    pub const SAND_VEIL: i64 = 8;
    pub const STATIC: i64 = 9;
    pub const VOLT_ABSORB: i64 = 10;
    pub const WATER_ABSORB: i64 = 11;
    pub const OBLIVIOUS: i64 = 12;
    pub const CLOUD_NINE: i64 = 13;
    pub const COMPOUND_EYES: i64 = 14;
    pub const INSOMNIA: i64 = 15;
    pub const IMMUNITY: i64 = 17;
    pub const FLASH_FIRE: i64 = 18;
    pub const SHIELD_DUST: i64 = 19;
    pub const OWN_TEMPO: i64 = 20;
    pub const SUCTION_CUPS: i64 = 21;
    pub const INTIMIDATE: i64 = 22;
    pub const SHADOW_TAG: i64 = 23;
    pub const ROUGH_SKIN: i64 = 24;
    pub const WONDER_GUARD: i64 = 25;
    pub const LEVITATE: i64 = 26;
    pub const EFFECT_SPORE: i64 = 27;
    pub const SYNCHRONIZE: i64 = 28;
    pub const CLEAR_BODY: i64 = 29;
    pub const NATURAL_CURE: i64 = 30;
    pub const SERENE_GRACE: i64 = 32;
    pub const SWIFT_SWIM: i64 = 33;
    pub const CHLOROPHYLL: i64 = 34;
    pub const TRACE: i64 = 36;
    pub const HUGE_POWER: i64 = 37;
    pub const POISON_POINT: i64 = 38;
    pub const INNER_FOCUS: i64 = 39;
    pub const MAGMA_ARMOR: i64 = 40;
    pub const WATER_VEIL: i64 = 41;
    pub const MAGNET_PULL: i64 = 42;
    pub const SOUNDPROOF: i64 = 43;
    pub const RAIN_DISH: i64 = 44;
    pub const SAND_STREAM: i64 = 45;
    pub const PRESSURE: i64 = 46;
    pub const THICK_FAT: i64 = 47;
    pub const EARLY_BIRD: i64 = 48;
    pub const FLAME_BODY: i64 = 49;
    pub const KEEN_EYE: i64 = 51;
    pub const HYPER_CUTTER: i64 = 52;
    pub const TRUANT: i64 = 54;
    pub const HUSTLE: i64 = 55;
    pub const CUTE_CHARM: i64 = 56;
    pub const STICKY_HOLD: i64 = 60;
    pub const SHED_SKIN: i64 = 61;
    pub const GUTS: i64 = 62;
    pub const MARVEL_SCALE: i64 = 63;
    pub const LIQUID_OOZE: i64 = 64;
    pub const OVERGROW: i64 = 65;
    pub const BLAZE: i64 = 66;
    pub const TORRENT: i64 = 67;
    pub const SWARM: i64 = 68;
    pub const ROCK_HEAD: i64 = 69;
    pub const DROUGHT: i64 = 70;
    pub const ARENA_TRAP: i64 = 71;
    pub const VITAL_SPIRIT: i64 = 72;
    pub const WHITE_SMOKE: i64 = 73;
    pub const PURE_POWER: i64 = 74;
    pub const SHELL_ARMOR: i64 = 75;
    pub const AIR_LOCK: i64 = 77;
}

mod it {
    pub const ORAN: i64 = 139;
    pub const SITRUS: i64 = 142;
    pub const LUM: i64 = 141;
    pub const PERSIM: i64 = 140;
    pub const BRIGHT_POWDER: i64 = 179;
    pub const WHITE_HERB: i64 = 180;
    pub const MACHO_BRACE: i64 = 181;
    pub const QUICK_CLAW: i64 = 183;
    pub const CHOICE_BAND: i64 = 186;
    pub const KINGS_ROCK: i64 = 187;
    pub const SOUL_DEW: i64 = 191;
    pub const DEEP_TOOTH: i64 = 192;
    pub const DEEP_SCALE: i64 = 193;
    pub const FOCUS_BAND: i64 = 196;
    pub const SCOPE_LENS: i64 = 198;
    pub const LEFTOVERS: i64 = 200;
    pub const LIGHT_BALL: i64 = 202;
    pub const SEA_INCENSE: i64 = 220;
    pub const SHELL_BELL: i64 = 219;
    pub const LAX_INCENSE: i64 = 221;
    pub const LUCKY_PUNCH: i64 = 222;
    pub const METAL_POWDER: i64 = 223;
    pub const THICK_CLUB: i64 = 224;
    pub const STICK: i64 = 225;
}

fn type_item(item: i64) -> Option<i64> {
    Some(match item {
        188 => 6,
        199 => 8,
        203 => 4,
        204 => 5,
        205 => 12,
        206 => 17,
        207 => 1,
        208 => 13,
        209 => 11,
        210 => 2,
        211 => 3,
        212 => 15,
        213 => 7,
        214 => 14,
        215 => 10,
        216 => 16,
        217 => 0,
        220 => 11,
        _ => return None,
    })
}
fn cure_berry(item: i64) -> Option<Status> {
    Some(match item {
        133 => Status::Par,
        134 => Status::Slp,
        135 => Status::Psn,
        136 => Status::Brn,
        137 => Status::Frz,
        _ => return None,
    })
}
fn pinch_berry(item: i64) -> Option<usize> {
    Some(match item {
        168 => ATK,
        169 => DEF,
        170 => SPE,
        171 => SPA,
        172 => SPD,
        _ => return None,
    })
}
fn heal_item(item: i64) -> i64 {
    match item {
        13 => 20,
        22 => 50,
        21 => 200,
        20 => 999,
        19 => 999,
        26 => 50,
        27 => 60,
        28 => 80,
        29 => 100,
        _ => 0,
    }
}
fn x_item(item: i64) -> Option<usize> {
    Some(match item {
        75 => ATK,
        76 => DEF,
        77 => SPE,
        78 => ACC,
        79 => SPA,
        _ => return None,
    })
}
pub fn is_sound(id: i64) -> bool {
    matches!(id, 45 | 46 | 47 | 48 | 103 | 173 | 253 | 304 | 319 | 320)
}
pub const STRUGGLE: i64 = 165;
pub fn left_out(e: i64) -> bool {
    matches!(e, 9 | 26 | 30 | 82 | 86 | 93 | 95 | 100 | 143 | 154 | 172 | 173 | 176 | 177 | 178 | 180 | 183 | 184 | 191 | 192 | 194 | 195 | 213)
}
/// [stat, amount, whose (0 user, 1 target)]
pub fn stage_move(e: i64) -> Option<&'static [(usize, i64, u8)]> {
    Some(match e {
        10 => &[(ATK, 1, 0)],
        11 => &[(DEF, 1, 0)],
        12 => &[(SPE, 1, 0)],
        13 => &[(SPA, 1, 0)],
        14 => &[(SPD, 1, 0)],
        15 => &[(ACC, 1, 0)],
        16 => &[(EVA, 1, 0)],
        18 => &[(ATK, -1, 1)],
        19 => &[(DEF, -1, 1)],
        20 => &[(SPE, -1, 1)],
        21 => &[(SPA, -1, 1)],
        22 => &[(SPD, -1, 1)],
        23 => &[(ACC, -1, 1)],
        24 => &[(EVA, -1, 1)],
        50 => &[(ATK, 2, 0)],
        51 => &[(DEF, 2, 0)],
        52 => &[(SPE, 2, 0)],
        53 => &[(SPA, 2, 0)],
        54 => &[(SPD, 2, 0)],
        55 => &[(ACC, 2, 0)],
        56 => &[(EVA, 2, 0)],
        58 => &[(ATK, -2, 1)],
        59 => &[(DEF, -2, 1)],
        60 => &[(SPE, -2, 1)],
        61 => &[(SPA, -2, 1)],
        62 => &[(SPD, -2, 1)],
        63 => &[(ACC, -2, 1)],
        64 => &[(EVA, -2, 1)],
        108 => &[(EVA, 1, 0)],
        156 => &[(DEF, 1, 0)],
        205 => &[(ATK, -1, 1), (DEF, -1, 1)],
        206 => &[(DEF, 1, 0), (SPD, 1, 0)],
        208 => &[(ATK, 1, 0), (DEF, 1, 0)],
        211 => &[(SPA, 1, 0), (SPD, 1, 0)],
        212 => &[(ATK, 1, 0), (SPE, 1, 0)],
        _ => return None,
    })
}
fn hit_status(e: i64) -> Option<Status> {
    Some(match e {
        2 => Status::Psn,
        4 => Status::Brn,
        5 => Status::Frz,
        6 => Status::Par,
        77 => Status::Psn,
        125 => Status::Brn,
        152 => Status::Par,
        155 => Status::Par,
        200 => Status::Brn,
        202 => Status::Tox,
        209 => Status::Psn,
        _ => return None,
    })
}
fn hit_stage(e: i64) -> Option<(usize, i64, u8)> {
    Some(match e {
        68 => (ATK, -1, 1),
        69 => (DEF, -1, 1),
        70 => (SPE, -1, 1),
        71 => (SPA, -1, 1),
        72 => (SPD, -1, 1),
        73 => (ACC, -1, 1),
        74 => (EVA, -1, 1),
        138 => (DEF, 1, 0),
        139 => (ATK, 1, 0),
        _ => return None,
    })
}
fn flinch(e: i64) -> bool {
    matches!(e, 31 | 75 | 92 | 146 | 150 | 158)
}
pub fn status_move(e: i64) -> Option<Status> {
    Some(match e {
        1 => Status::Slp,
        33 => Status::Tox,
        66 => Status::Psn,
        67 => Status::Par,
        167 => Status::Brn,
        _ => return None,
    })
}
fn on_foe(e: i64) -> bool {
    matches!(e, 28 | 49 | 57 | 84 | 90 | 91 | 94 | 106 | 107 | 113 | 118 | 120 | 165 | 166 | 168 | 175 | 187 | 199)
}
fn heals(e: i64) -> bool {
    matches!(e, 32 | 132 | 133 | 134 | 157)
}
pub fn charges(e: i64) -> bool {
    matches!(e, 39 | 75 | 145 | 151 | 155)
}
fn always_hits(e: i64) -> bool {
    matches!(e, 17 | 78)
}
pub fn fixed_effect(e: i64) -> bool {
    matches!(e, 38 | 40 | 41 | 87 | 88 | 89 | 130 | 144 | 189)
}
fn away_hit(e: i64) -> Away {
    match e {
        147 => Away::Dig,
        149 | 146 | 152 => Away::Fly,
        _ => Away::None,
    }
}
fn hits_of(e: i64) -> i64 {
    match e {
        29 => 3,
        44 => 2,
        77 => 2,
        104 => 3,
        _ => 0,
    }
}
fn weather_move(e: i64) -> Weather {
    match e {
        115 => Weather::Sand,
        136 => Weather::Rain,
        137 => Weather::Sun,
        164 => Weather::Hail,
        _ => Weather::None,
    }
}

#[inline]
pub fn is_physical(ty: i64) -> bool {
    ty < MYSTERY
}
#[inline]
pub fn has_type(mon: &Mon, t: i64) -> bool {
    mon.types[0] == t || mon.types[1] == t
}
#[inline]
fn staged(v: i64, s: i64) -> i64 {
    let (n, d) = STAGE[(s + 6) as usize];
    (v * n).div_euclid(d)
}
#[inline]
fn fine(m: &Mon) -> f64 {
    m.hp as f64 / m.max as f64
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Status {
    #[default]
    None,
    Slp,
    Psn,
    Tox,
    Brn,
    Par,
    Frz,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Weather {
    #[default]
    None,
    Sun,
    Rain,
    Sand,
    Hail,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Away {
    #[default]
    None,
    Dig,
    Fly,
    Dive,
}

/// What lasts only while a Pokémon stays in: battle.js's `vol`. 0 / false / None = not there.
#[derive(Clone, Debug, Default)]
pub struct Vol {
    pub here: bool,
    pub old: bool,
    /// None is JavaScript's undefined: after a switch `hurt` is missing, and adding to it gives NaN.
    pub hurt: Option<i64>,
    pub hurt_by: Option<(i64, bool)>,
    pub flinch: bool,
    pub protect: bool,
    pub endure: bool,
    pub focusing: bool,
    pub leaving: bool,
    pub recharge: bool,
    pub loaf: bool,
    pub locked: Option<(i64, i64)>,
    pub charging: i64,
    pub away: Away,
    pub rollout: i64,
    pub uproar: bool,
    pub last: i64,
    pub taunt: i64,
    pub confused: i64,
    pub love: bool,
    pub choice: i64,
    pub bond: bool,
    pub raging: bool,
    pub fury: i64,
    pub shield: i64,
    pub charged: bool,
    pub power: i64,
    pub curl: bool,
    pub stock: i64,
    pub minimized: bool,
    pub landed: i64,
    pub trap: i64,
    pub sub: i64,
    pub focus: bool,
    pub seeded: bool,
    pub ingrain: bool,
    pub curse: bool,
    pub perish: i64,
    pub mean_look: bool,
    pub nightmare: bool,
    pub foresight: bool,
    pub torment: bool,
    pub encore: Option<(i64, i64)>,
    pub lock_on: i64,
    pub yawn: i64,
    pub flash_fire: bool,
    pub mud_sport: bool,
    pub water_sport: bool,
}
impl Vol {
    #[inline]
    pub fn hurt_truthy(&self) -> bool {
        matches!(self.hurt, Some(x) if x != 0)
    }
}

#[derive(Clone, Debug)]
pub struct AsWas {
    moves: Vec<i64>,
    pp: Vec<i64>,
    stats: [i64; 6],
    species: i64,
    weight: i64,
}

#[derive(Clone, Debug)]
pub struct Mon {
    pub species: i64,
    pub level: i64,
    pub stats: [i64; 6],
    pub types: [i64; 2],
    pub ability: i64,
    pub item: i64,
    pub moves: Vec<i64>,
    pub pp: Vec<i64>,
    pub hp: i64,
    pub max: i64,
    pub status: Status,
    pub sleep: i64,
    pub tox: i64,
    pub ivs: [i64; 6],
    pub happiness: i64,
    pub weight: i64,
    /// 0 none, b'm', b'f'
    pub gender: u8,
    pub own_types: [i64; 2],
    pub own_ability: i64,
    pub mine: bool,
    pub side: usize,
    pub stages: [i64; 8],
    pub vol: Vol,
    pub dealt: f64,
    pub kos: i64,
    pub as_was: Option<Box<AsWas>>,
}

/// The input of makeMon.
#[derive(Clone, Debug, Deserialize, Default)]
pub struct MonSpec {
    pub species: i64,
    pub level: i64,
    #[serde(default)]
    pub ivs: Option<Vec<i64>>,
    #[serde(default)]
    pub iv: Option<i64>,
    #[serde(default)]
    pub evs: Option<Vec<i64>>,
    #[serde(default)]
    pub nature: Option<i64>,
    #[serde(default)]
    pub ability: Option<i64>,
    #[serde(default)]
    pub item: Option<i64>,
    #[serde(default)]
    pub moves: Option<Vec<i64>>,
    #[serde(default)]
    pub happiness: Option<i64>,
    #[serde(default)]
    pub gender: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TrainerSpec {
    pub mons: Vec<MonSpec>,
    #[serde(default)]
    pub ai: Option<i64>,
    #[serde(default)]
    pub items: Option<Vec<i64>>,
}

pub fn make_mon(data: &Data, m: &MonSpec) -> Mon {
    let sp = data.species(m.species);
    let ivs: Vec<i64> = m.ivs.clone().unwrap_or_else(|| vec![m.iv.unwrap_or(31); 6]);
    let evs: Vec<i64> = m.evs.clone().unwrap_or_else(|| vec![0; 6]);
    let nature = m.nature.unwrap_or(0);
    let up = nature / 5 + 1;
    let down = nature % 5 + 1;
    let mut stats = [0i64; 6];
    for i in 0..6 {
        let base = sp.stats[i];
        let n = ((2 * base + ivs[i] + evs[i] / 4) * m.level) / 100;
        stats[i] = if i == HP {
            if m.species == 303 {
                1
            } else {
                n + m.level + 10
            }
        } else if up == down {
            n + 5
        } else if i as i64 == up {
            ((n + 5) * 110) / 100
        } else if i as i64 == down {
            ((n + 5) * 90) / 100
        } else {
            n + 5
        };
    }
    let moves: Vec<i64> = m.moves.clone().unwrap_or_default().into_iter().filter(|&id| data.mv(id).is_some()).collect();
    let gender = if sp.gender == 255 {
        0
    } else if sp.gender == 0 {
        b'm'
    } else if sp.gender == 254 {
        b'f'
    } else {
        match m.gender.as_deref() {
            Some("m") => b'm',
            Some("f") => b'f',
            _ => {
                if ((m.species * 7 + m.level) & 255) < sp.gender {
                    b'f'
                } else {
                    b'm'
                }
            }
        }
    };
    let ability = m.ability.unwrap_or_else(|| sp.abilities.first().copied().unwrap_or(0));
    let types = [sp.types[0], sp.types[1]];
    let mut iv6 = [0i64; 6];
    for (k, v) in ivs.iter().take(6).enumerate() {
        iv6[k] = *v;
    }
    Mon {
        species: m.species,
        level: m.level,
        stats,
        types,
        ability,
        item: m.item.unwrap_or(0),
        pp: moves.iter().map(|&id| data.m(id).pp).collect(),
        moves,
        hp: stats[HP],
        max: stats[HP],
        status: Status::None,
        sleep: 0,
        tox: 0,
        ivs: iv6,
        happiness: m.happiness.unwrap_or(70),
        weight: sp.weight,
        gender,
        own_types: types,
        own_ability: ability,
        mine: false,
        side: 0,
        stages: [0; 8],
        vol: Vol::default(),
        dealt: 0.0,
        kos: 0,
        as_was: None,
    }
}

/// The field as a move sees it: {weather, badges}.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub weather: Weather,
    pub badges: i64,
}

/// What a defender's side contributes to damage.
#[derive(Clone, Copy, Default)]
pub struct Walls {
    pub reflect: bool,
    pub light_screen: bool,
}

// ---------- damage ----------
pub fn type_mod(data: &Data, ty: i64, mon: &Mon, foresight: bool) -> f64 {
    if ty == GROUND && mon.ability == ab::LEVITATE {
        return 0.0;
    }
    if (mon.ability == ab::VOLT_ABSORB && ty == ELECTRIC) || (mon.ability == ab::WATER_ABSORB && ty == WATER) || (mon.ability == ab::FLASH_FIRE && ty == FIRE) {
        return 0.0;
    }
    let mut x = 1.0f64;
    for &(a, d, m) in &data.chart {
        if a != ty || (foresight && m == 0 && d == GHOST) {
            continue;
        }
        if mon.types[0] == d {
            x *= m as f64 / 10.0;
        }
        if mon.types[1] == d && mon.types[1] != mon.types[0] {
            x *= m as f64 / 10.0;
        }
    }
    if mon.ability == ab::WONDER_GUARD && x <= 1.0 && ty != MYSTERY {
        0.0
    } else {
        x
    }
}

fn hidden_power(ivs: &[i64; 6]) -> (i64, i64) {
    let (mut t, mut p) = (0i64, 0i64);
    for (i, iv) in ivs.iter().enumerate() {
        t += (iv & 1) << i;
        p += ((iv >> 1) & 1) << i;
    }
    let mut ty = (t * 15) / 63 + 1;
    if ty >= MYSTERY {
        ty += 1;
    }
    (ty, (p * 40) / 63 + 30)
}

/// A move's type and power as used now.
pub fn move_facts(mv: &Move, a: &Mon, d: &Mon, st: &Field) -> (i64, i64) {
    let av = &a.vol;
    let (mut ty, mut power) = (mv.ty, mv.power);
    match mv.effect {
        135 => return hidden_power(&a.ivs),
        99 => {
            let n = (a.hp * 48) / a.max;
            power = if n <= 1 {
                200
            } else if n <= 4 {
                150
            } else if n <= 9 {
                100
            } else if n <= 16 {
                80
            } else if n <= 32 {
                40
            } else {
                20
            };
        }
        121 => power = (10 * a.happiness) / 25,
        123 => power = (10 * (255 - a.happiness)) / 25,
        190 => power = 1.max((power * a.hp) / a.max),
        196 => {
            let kg = d.weight;
            power = if kg < 100 {
                20
            } else if kg < 250 {
                40
            } else if kg < 500 {
                60
            } else if kg < 1000 {
                80
            } else if kg < 2000 {
                100
            } else {
                120
            };
        }
        203 => {
            ty = match st.weather {
                Weather::Rain => WATER,
                Weather::Sun => FIRE,
                Weather::Hail => ICE,
                Weather::Sand => ROCK,
                Weather::None => ty,
            }
        }
        117 => {
            power <<= 4.min(av.rollout);
            if av.curl {
                power *= 2;
            }
        }
        119 => power <<= 4.min(av.fury),
        161 => power = 100 * av.stock,
        126 => power = if av.power != 0 { av.power } else { 71 },
        122 => power = if av.power != 0 { av.power } else { 52 },
        104 => power = if av.power != 0 { av.power } else { 10 },
        _ => {}
    }
    (ty, power)
}

#[allow(clippy::too_many_arguments)]
pub fn plain_damage(ty: i64, mut power: i64, effect: i64, a: &Mon, d: &Mon, walls: Walls, st: &Field, crit: bool) -> i64 {
    let (as_, ds, av, dv) = (&a.stages, &d.stages, &a.vol, &d.vol);
    let phys = is_physical(ty);
    let badge = st.badges;
    let (mut atk, mut def, mut spa, mut spd) = (a.stats[ATK], d.stats[DEF], a.stats[SPA], d.stats[SPD]);
    if a.ability == ab::HUGE_POWER || a.ability == ab::PURE_POWER {
        atk *= 2;
    }
    if a.mine {
        if badge >= 1 {
            atk = (atk * 110) / 100;
        }
        if badge >= 7 {
            spa = (spa * 110) / 100;
        }
    }
    if d.mine {
        if badge >= 5 {
            def = (def * 110) / 100;
        }
        if badge >= 7 {
            spd = (spd * 110) / 100;
        }
    }
    if type_item(a.item) == Some(ty) {
        let more = if a.item == it::SEA_INCENSE { 105 } else { 110 };
        if phys {
            atk = (atk * more) / 100;
        } else {
            spa = (spa * more) / 100;
        }
    }
    if a.item == it::CHOICE_BAND {
        atk = (atk * 150) / 100;
    }
    if a.item == it::SOUL_DEW && (a.species == 407 || a.species == 408) {
        spa = (spa * 150) / 100;
    }
    if d.item == it::SOUL_DEW && (d.species == 407 || d.species == 408) {
        spd = (spd * 150) / 100;
    }
    if a.item == it::DEEP_TOOTH && a.species == 373 {
        spa *= 2;
    }
    if d.item == it::DEEP_SCALE && d.species == 373 {
        spd *= 2;
    }
    if a.item == it::LIGHT_BALL && a.species == 25 {
        spa *= 2;
    }
    if d.item == it::METAL_POWDER && d.species == 132 {
        def *= 2;
    }
    if a.item == it::THICK_CLUB && (a.species == 104 || a.species == 105) {
        atk *= 2;
    }
    if d.ability == ab::THICK_FAT && (ty == FIRE || ty == ICE) {
        spa /= 2;
    }
    if a.ability == ab::HUSTLE {
        atk = (atk * 150) / 100;
    }
    if a.ability == ab::GUTS && a.status != Status::None {
        atk = (atk * 150) / 100;
    }
    if d.ability == ab::MARVEL_SCALE && d.status != Status::None {
        def = (def * 150) / 100;
    }
    if ty == ELECTRIC && (av.mud_sport || dv.mud_sport) {
        power /= 2;
    }
    if ty == FIRE && (av.water_sport || dv.water_sport) {
        power /= 2;
    }
    if a.hp <= a.max / 3 {
        let pinch = if ty == GRASS {
            ab::OVERGROW
        } else if ty == FIRE {
            ab::BLAZE
        } else if ty == WATER {
            ab::TORRENT
        } else if ty == BUG {
            ab::SWARM
        } else {
            -1
        };
        if a.ability == pinch {
            power = (150 * power) / 100;
        }
    }
    if effect == 7 {
        def /= 2;
    }
    let hit = if phys {
        if crit && as_[ATK] <= 0 {
            atk
        } else {
            staged(atk, as_[ATK])
        }
    } else if crit && as_[SPA] <= 0 {
        spa
    } else {
        staged(spa, as_[SPA])
    };
    let wall = if phys {
        if crit && ds[DEF] >= 0 {
            def
        } else {
            staged(def, ds[DEF])
        }
    } else if crit && ds[SPD] >= 0 {
        spd
    } else {
        staged(spd, ds[SPD])
    };
    let mut dmg = ((hit * power * ((2 * a.level) / 5 + 2)) / 1.max(wall)) / 50;
    if phys {
        if a.status == Status::Brn && a.ability != ab::GUTS {
            dmg /= 2;
        }
        if walls.reflect && !crit {
            dmg /= 2;
        }
        if dmg == 0 {
            dmg = 1;
        }
    } else {
        if walls.light_screen && !crit {
            dmg /= 2;
        }
        let w = st.weather;
        if w == Weather::Rain {
            if ty == FIRE {
                dmg /= 2;
            } else if ty == WATER {
                dmg = (15 * dmg) / 10;
            }
        }
        if w != Weather::None && w != Weather::Sun && effect == 151 {
            dmg /= 2;
        }
        if w == Weather::Sun {
            if ty == FIRE {
                dmg = (15 * dmg) / 10;
            } else if ty == WATER {
                dmg /= 2;
            }
        }
        if av.flash_fire && ty == FIRE {
            dmg = (15 * dmg) / 10;
        }
    }
    dmg + 2
}

pub fn base_damage(data: &Data, id: i64, a: &Mon, d: &Mon, walls: Walls, st: &Field, crit: bool) -> i64 {
    let mv = data.m(id);
    let (ty, power) = move_facts(mv, a, d, st);
    if power == 0 || d.hp <= 0 {
        return 0;
    }
    let (av, dv) = (&a.vol, &d.vol);
    let mut dmg = plain_damage(ty, power, mv.effect, a, d, walls, st, crit);
    let mut times = if crit { 2 } else { 1 };
    if mv.effect == 169 && matches!(a.status, Status::Brn | Status::Psn | Status::Tox | Status::Par) {
        times *= 2;
    }
    if mv.effect == 203 && st.weather != Weather::None {
        times *= 2;
    }
    if mv.effect == 171 && d.status == Status::Par {
        times *= 2;
    }
    if mv.effect == 185 && av.hurt_truthy() {
        times *= 2;
    }
    if mv.effect == 128 && dv.leaving {
        times *= 2;
    }
    if mv.effect == 150 && dv.minimized {
        times *= 2;
    }
    if dv.away != Away::None && mv.effect != 152 && away_hit(mv.effect) == dv.away {
        times *= 2;
    }
    dmg *= times;
    if av.charged && ty == ELECTRIC {
        dmg *= 2;
    }
    if id == STRUGGLE {
        return dmg;
    }
    if ty == GROUND && d.ability == ab::LEVITATE {
        return 0;
    }
    if d.ability == ab::WONDER_GUARD && type_mod(data, ty, d, dv.foresight) == 0.0 {
        return 0;
    }
    if has_type(a, ty) {
        dmg = (dmg * 15) / 10;
    }
    let once = d.types[0] == d.types[1];
    for &(t, on, m) in &data.chart {
        if t != ty || (dv.foresight && m == 0 && on == GHOST) {
            continue;
        }
        for k in 0..(if once { 1 } else { 2 }) {
            if d.types[k] != on {
                continue;
            }
            if m == 0 {
                return 0;
            }
            dmg = 1.max((dmg * m) / 10);
        }
    }
    dmg
}

#[inline]
pub fn roll(base: i64, r: i64) -> i64 {
    if base != 0 {
        1.max((base * r) / 100)
    } else {
        0
    }
}

pub fn fixed_damage(data: &Data, id: i64, a: &Mon, d: &Mon) -> Option<(i64, i64)> {
    let mv = data.m(id);
    if !fixed_effect(mv.effect) {
        return None;
    }
    if type_mod(data, mv.ty, d, false) == 0.0 {
        return Some((0, 0));
    }
    Some(match mv.effect {
        41 => (40, 40),
        130 => (20, 20),
        87 => (a.level, a.level),
        40 => {
            let n = 1.max(d.hp / 2);
            (n, n)
        }
        88 => (1.max(a.level / 2), (a.level * 3) / 2),
        189 => {
            let n = 0.max(d.hp - a.hp);
            (n, n)
        }
        38 => {
            if d.ability == ab::STURDY || d.level > a.level {
                (0, 0)
            } else {
                (d.hp, d.hp)
            }
        }
        _ => (0, 0),
    })
}

/// What the trainers' AI goes by: the move as printed.
pub fn move_base(data: &Data, id: i64, a: &Mon, d: &Mon, walls: Walls, st: &Field) -> i64 {
    let (ty, power, effect) = match data.mv(id) {
        Some(m) => (m.ty, m.power, m.effect),
        None => (0, 0, 0),
    };
    let dmg = plain_damage(ty, power, effect, a, d, walls, st, false);
    if a.vol.charged && ty == ELECTRIC {
        dmg * 2
    } else {
        dmg
    }
}
/// The same-type bonus and type chart on their own: (dmg, none).
pub fn type_step(data: &Data, id: i64, a: &Mon, d: &Mon, mut dmg: i64) -> (i64, bool) {
    let ty = data.m(id).ty;
    let mut none = ty == GROUND && d.ability == ab::LEVITATE;
    if has_type(a, ty) {
        dmg = (dmg * 15) / 10;
    }
    if none {
        return (dmg, none);
    }
    let once = d.types[0] == d.types[1];
    for &(t, on, m) in &data.chart {
        if t != ty || (d.vol.foresight && m == 0 && on == GHOST) {
            continue;
        }
        for k in 0..(if once { 1 } else { 2 }) {
            if d.types[k] != on {
                continue;
            }
            dmg = (dmg * m) / 10;
            if m == 0 {
                none = true;
            } else if dmg == 0 {
                dmg = 1;
            }
        }
    }
    (dmg, none)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Block {
    No,
    Heal,
    Fire,
    Sound,
    Damp,
}
pub fn blocked(data: &Data, id: i64, a: &Mon, d: &Mon, st: &Field) -> Block {
    let mv = data.m(id);
    let (ty, _) = move_facts(mv, a, d, st);
    if d.ability == ab::VOLT_ABSORB && ty == ELECTRIC {
        return Block::Heal;
    }
    if d.ability == ab::WATER_ABSORB && ty == WATER {
        return Block::Heal;
    }
    if d.ability == ab::FLASH_FIRE && ty == FIRE && d.status != Status::Frz {
        return Block::Fire;
    }
    if d.ability == ab::SOUNDPROOF && is_sound(id) {
        return Block::Sound;
    }
    if mv.effect == 7 && (d.ability == ab::DAMP || a.ability == ab::DAMP) {
        return Block::Damp;
    }
    Block::No
}

pub fn expected(data: &Data, id: i64, a: &Mon, d: &Mon, walls: Walls, st: &Field) -> f64 {
    let mv = data.m(id);
    let e = mv.effect;
    let mut dmg: f64;
    if let Some((lo, hi)) = fixed_damage(data, id, a, d) {
        dmg = (lo + hi) as f64 / 2.0;
    } else {
        if mv.power == 0 || blocked(data, id, a, d, st) != Block::No {
            return 0.0;
        }
        if (e == 8 && d.status != Status::Slp) || (e == 92 && a.status != Status::Slp) || (e == 158 && a.vol.old) {
            return 0.0;
        }
        let h = hits_of(e);
        dmg = base_damage(data, id, a, d, walls, st, false) as f64 * 0.925 * (if h != 0 { h } else { 1 }) as f64 * 1.06;
        if e == 80 || (charges(e) && !(e == 151 && st.weather == Weather::Sun)) {
            dmg *= 0.55;
        }
        if e == 170 {
            dmg *= 0.3;
        }
        if e == 148 {
            dmg *= 0.5;
        }
    }
    if dmg == 0.0 {
        return dmg;
    }
    dmg * chance_to_hit(data, id, a, d, st)
}

pub fn chance_to_hit(data: &Data, id: i64, a: &Mon, d: &Mon, st: &Field) -> f64 {
    let mv = data.m(id);
    let w = st.weather;
    if mv.acc == 0 || always_hits(mv.effect) || a.vol.lock_on != 0 {
        return 1.0;
    }
    if mv.effect == 38 {
        return 0f64.max(1f64.min((mv.acc + a.level - d.level) as f64 / 100.0));
    }
    if mv.effect == 152 && w == Weather::Rain {
        return 1.0;
    }
    let ev = if d.vol.foresight { 0 } else { d.stages[EVA] };
    let idx = 0.max(12.min(a.stages[ACC] + 6 - ev));
    let (n, m) = ACC_STAGE[idx as usize];
    let mut c = (n * (if mv.effect == 152 && w == Weather::Sun { 50 } else { mv.acc })) / m;
    if a.ability == ab::COMPOUND_EYES {
        c = (c * 130) / 100;
    }
    if d.ability == ab::SAND_VEIL && w == Weather::Sand {
        c = (c * 80) / 100;
    }
    if a.ability == ab::HUSTLE && is_physical(mv.ty) {
        c = (c * 80) / 100;
    }
    if d.item == it::BRIGHT_POWDER {
        c = (c * 90) / 100;
    }
    if d.item == it::LAX_INCENSE {
        c = (c * 95) / 100;
    }
    100.min(c) as f64 / 100.0
}

pub fn speed_of(mon: &Mon, st: &Field) -> i64 {
    let mut s = mon.stats[SPE];
    if (mon.ability == ab::SWIFT_SWIM && st.weather == Weather::Rain) || (mon.ability == ab::CHLOROPHYLL && st.weather == Weather::Sun) {
        s *= 2;
    }
    s = staged(s, mon.stages[SPE]);
    if mon.mine && st.badges >= 3 {
        s = (s * 110) / 100;
    }
    if mon.item == it::MACHO_BRACE {
        s /= 2;
    }
    if mon.status == Status::Par {
        s / 4
    } else {
        s
    }
}

// ---------- one battle ----------
#[derive(Clone, Debug, Default)]
pub struct Future {
    turns: i64,
    dmg: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Side {
    pub mons: Vec<Mon>,
    pub at: usize,
    pub spikes: i64,
    pub seen: Vec<i64>,
    pub shown: i64,
    pub items: Vec<i64>,
    pub switched: i64,
    pub reflect: i64,
    pub light_screen: i64,
    pub safeguard: i64,
    pub mist: i64,
    pub wish: i64,
    pub future: Option<Future>,
    pub used_item: i64,
}

#[derive(Clone, Copy, Debug)]
pub enum Act {
    Move { mv: i64, slot: i64, forced: bool },
    Switch(usize),
    Item { item: i64, slot: usize },
    Done,
}
impl Act {
    fn move_id(&self) -> Option<i64> {
        match self {
            Act::Move { mv, .. } => Some(*mv),
            _ => None,
        }
    }
}

/// A Pokémon in the battle: (side, party slot).
pub type R = (usize, usize);

pub struct BattleResult {
    pub win: bool,
    pub left: [usize; 2],
    pub turns: i64,
    pub drawn: bool,
}

pub struct Battle<'a> {
    pub data: &'a Data,
    s: u32,
    pub ai: i64,
    pub weather: Weather,
    pub wturns: i64,
    pub badges: i64,
    pub turn: i64,
    pub sides: [Side; 2],
    pub last_move: i64,
}

const FOREVER: i64 = i64::MAX / 4;

impl<'a> Battle<'a> {
    pub fn new(data: &'a Data, mine: &[Mon], theirs: &[Mon], seed: u32, badges: i64, ai: i64, items: &[i64]) -> Battle<'a> {
        let mk = |team: &[Mon], i: usize| {
            let mons = team
                .iter()
                .map(|m| {
                    let mut m = m.clone();
                    m.mine = i == 0;
                    m.side = i;
                    m.stages = [0; 8];
                    m.vol = Vol { here: true, ..Vol::default() };
                    m.dealt = 0.0;
                    m.kos = 0;
                    m
                })
                .collect();
            Side { mons, items: if i == 1 { items.to_vec() } else { vec![] }, ..Side::default() }
        };
        Battle { data, s: seed, ai, weather: Weather::None, wturns: 0, badges, turn: 0, sides: [mk(mine, 0), mk(theirs, 1)], last_move: 0 }
    }

    /// mulberry32, as battle.js has it.
    #[inline]
    pub fn rnd(&mut self, n: u32) -> u32 {
        self.s = self.s.wrapping_add(0x6d2b79f5);
        let mut t = self.s;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        (t ^ (t >> 14)) % n
    }
    #[inline]
    fn chance(&mut self, pct: i64) -> bool {
        (self.rnd(100) as i64) < pct
    }
    #[inline]
    pub fn mon(&self, r: R) -> &Mon {
        &self.sides[r.0].mons[r.1]
    }
    #[inline]
    pub fn mon_mut(&mut self, r: R) -> &mut Mon {
        &mut self.sides[r.0].mons[r.1]
    }
    #[inline]
    pub fn act(&self, i: usize) -> R {
        (i, self.sides[i].at)
    }
    #[inline]
    pub fn walls(&self, r: R) -> Walls {
        let s = &self.sides[r.0];
        Walls { reflect: s.reflect != 0, light_screen: s.light_screen != 0 }
    }
    #[inline]
    pub fn st(&self) -> Field {
        Field { weather: self.weather, badges: self.badges }
    }
    fn show(&mut self, r: R) {
        let a = self.mon(r).ability;
        self.sides[r.0].shown = a;
    }
    pub fn is_new(&self, r: R) -> bool {
        !self.mon(r).vol.old
    }

    pub fn run(&mut self, max_turns: i64) -> BattleResult {
        let st = self.st();
        let faster = if speed_of(self.mon(self.act(0)), &st) >= speed_of(self.mon(self.act(1)), &st) { 0 } else { 1 };
        self.on_enter(faster);
        self.on_enter(1 - faster);
        while self.turn < max_turns && !self.over() {
            self.step();
        }
        let left = [0, 1].map(|i| self.sides[i].mons.iter().filter(|m| m.hp > 0).count());
        BattleResult { win: left[1] == 0 && left[0] > 0, left, turns: self.turn, drawn: left[0] > 0 && left[1] > 0 }
    }
    pub fn over(&self) -> bool {
        self.sides.iter().any(|s| s.mons.iter().all(|m| m.hp <= 0))
    }

    // ---------- coming in and out ----------
    fn on_enter(&mut self, i: usize) {
        let me = self.act(i);
        let foe = self.act(1 - i);
        if self.mon(me).hp <= 0 {
            return;
        }
        let spikes = self.sides[i].spikes;
        if spikes != 0 && !has_type(self.mon(me), FLYING) && self.mon(me).ability != ab::LEVITATE {
            let n = self.mon(me).max / [0, 8, 6, 4][spikes as usize];
            self.hurt(me, n);
            if self.mon(me).hp <= 0 {
                return;
            }
        }
        if self.mon(me).ability == ab::TRACE && self.mon(foe).hp > 0 {
            let a = self.mon(foe).ability;
            self.mon_mut(me).ability = a;
        }
        let w = match self.mon(me).ability {
            ab::DRIZZLE => Weather::Rain,
            ab::DROUGHT => Weather::Sun,
            ab::SAND_STREAM => Weather::Sand,
            _ => Weather::None,
        };
        if w != Weather::None && self.weather != w {
            self.weather = w;
            self.wturns = FOREVER;
            self.show(me);
        }
        if self.mon(me).ability == ab::INTIMIDATE && self.mon(foe).hp > 0 && self.mon(foe).vol.sub == 0 {
            self.show(me);
            self.stage(foe, ATK, -1, Some(me));
        }
        self.cure_by_ability(me);
    }
    pub fn swap(&mut self, i: usize, to: usize, baton: bool) {
        let out = self.act(i);
        if self.mon(out).ability == ab::NATURAL_CURE {
            self.mon_mut(out).status = Status::None;
        }
        let ov = self.mon(out).vol.clone();
        let stages = self.mon(out).stages;
        self.reset(out);
        self.mon_mut(out).tox = 0;
        self.sides[i].at = to;
        if let Some(ai) = &self.data.ai {
            if !ai.kanto {
                self.sides[i].shown = 0;
            }
        }
        let mon = (i, to);
        self.reset(mon);
        if baton {
            let m = self.mon_mut(mon);
            m.stages = stages;
            m.vol = Vol { sub: ov.sub, confused: ov.confused, focus: ov.focus, seeded: ov.seeded, ingrain: ov.ingrain, curse: ov.curse, perish: ov.perish, ..Vol::default() };
        }
        let foe = self.act(1 - i);
        let fv = &mut self.mon_mut(foe).vol;
        fv.trap = 0;
        fv.mean_look = false;
        fv.love = false;
        self.on_enter(i);
    }
    fn reset(&mut self, r: R) {
        let m = self.mon_mut(r);
        m.stages = [0; 8];
        m.vol = Vol::default();
        if let Some(w) = m.as_was.take() {
            m.moves = w.moves;
            m.pp = w.pp;
            m.stats = w.stats;
            m.species = w.species;
            m.weight = w.weight;
        }
        m.types = m.own_types;
        m.ability = m.own_ability;
    }
    pub fn can_switch(&self, i: usize) -> bool {
        let mon = self.mon(self.act(i));
        let foe = self.mon(self.act(1 - i));
        if mon.vol.trap != 0 || mon.vol.mean_look || mon.vol.ingrain {
            return false;
        }
        if foe.hp <= 0 {
            return true;
        }
        if foe.ability == ab::SHADOW_TAG {
            return false;
        }
        if foe.ability == ab::ARENA_TRAP && !has_type(mon, FLYING) && mon.ability != ab::LEVITATE {
            return false;
        }
        !(foe.ability == ab::MAGNET_PULL && has_type(mon, STEEL))
    }
    pub fn bench(&self, i: usize) -> Vec<usize> {
        let s = &self.sides[i];
        (0..s.mons.len()).filter(|&k| k != s.at && s.mons[k].hp > 0).collect()
    }

    // ---------- a turn ----------
    fn step(&mut self) {
        self.turn += 1;
        self.last_move = 0;
        let mons = [self.act(0), self.act(1)];
        for &m in &mons {
            let v = &mut self.mon_mut(m).vol;
            v.hurt = Some(0);
            v.hurt_by = None;
            v.flinch = false;
            v.protect = false;
            v.endure = false;
            v.focusing = false;
        }
        let a0 = self.choose(0);
        let a1 = self.choose(1);
        let mut acts = [a0, a1];
        let effect = |b: &Battle, a: &Act| -> i64 {
            match a.move_id() {
                Some(id) => b.data.m(id).effect,
                None => -1,
            }
        };
        for i in 0..2 {
            if effect(self, &acts[i]) == 170 {
                self.mon_mut(mons[i]).vol.focusing = true;
            }
        }
        for i in 0..2 {
            let to = match acts[i] {
                Act::Switch(to) => to,
                _ => continue,
            };
            if effect(self, &acts[1 - i]) == 128 {
                self.mon_mut(mons[i]).vol.leaving = true;
                let a = acts[1 - i];
                self.use_move(1 - i, a, false);
                acts[1 - i] = Act::Done;
                self.mon_mut(mons[i]).vol.leaving = false;
            }
            if self.mon(mons[i]).hp > 0 {
                self.swap(i, to, false);
            }
        }
        for i in 0..2 {
            if let Act::Item { item, slot } = acts[i] {
                if item != 0 {
                    self.use_item(i, item, slot);
                }
            }
        }
        let order = self.order(&acts);
        for &i in &order {
            if self.over() {
                break;
            }
            if acts[i].move_id().is_none() || self.mon(mons[i]).hp <= 0 || self.act(i) != mons[i] {
                continue;
            }
            let first = order[0] == i && acts[1 - i].move_id().is_some();
            self.use_move(i, acts[i], first);
            self.berries();
        }
        if !self.over() {
            self.end_turn();
        }
        self.refill();
    }
    fn refill(&mut self) {
        for i in [1, 0] {
            if self.mon(self.act(i)).hp <= 0 && !self.bench(i).is_empty() {
                let n = self.next_mon(i);
                self.swap(i, n, false);
                let a = self.act(i);
                self.mon_mut(a).vol.here = true;
            }
        }
        if !self.over() && (0..2).any(|i| self.mon(self.act(i)).hp <= 0) {
            self.refill();
        }
    }
    fn order(&mut self, acts: &[Act; 2]) -> [usize; 2] {
        let prio = [0, 1].map(|i| acts[i].move_id().map(|id| self.data.m(id).prio).unwrap_or(0));
        if prio[0] != prio[1] {
            return if prio[0] > prio[1] { [0, 1] } else { [1, 0] };
        }
        let mut s = [0i64; 2];
        for i in 0..2 {
            let r = self.act(i);
            let claw = if self.mon(r).item == it::QUICK_CLAW && self.chance(20) { 1_000_000 } else { 0 };
            let f = self.field();
            s[i] = claw + speed_of(self.mon(r), &f);
        }
        if s[0] == s[1] {
            return if self.rnd(2) != 0 { [0, 1] } else { [1, 0] };
        }
        if s[0] > s[1] {
            [0, 1]
        } else {
            [1, 0]
        }
    }

    // ---------- hurting, healing, statuses, stages ----------
    fn hurt(&mut self, r: R, n: i64) -> i64 {
        let m = self.mon_mut(r);
        let n = m.hp.min(1.max(n));
        m.hp -= n;
        if m.hp <= 0 {
            self.faint(r);
        }
        n
    }
    fn faint(&mut self, r: R) {
        self.mon_mut(r).hp = 0;
        let other = self.act(if self.mon(r).mine { 1 } else { 0 });
        self.mon_mut(other).kos += 1;
    }
    fn heal(&mut self, r: R, n: i64) -> bool {
        let m = self.mon_mut(r);
        if m.hp <= 0 || m.hp >= m.max {
            return false;
        }
        m.hp = m.max.min(m.hp + 1.max(n));
        true
    }
    pub fn can_status(&self, r: R, s: Status, by: Option<R>) -> bool {
        let mon = self.mon(r);
        let side = &self.sides[r.0];
        if mon.hp <= 0 || mon.status != Status::None || (mon.vol.sub != 0 && by != Some(r)) || (side.safeguard != 0 && by != Some(r)) {
            return false;
        }
        let a = mon.ability;
        if (s == Status::Psn || s == Status::Tox) && (has_type(mon, POISON) || has_type(mon, STEEL) || a == ab::IMMUNITY) {
            return false;
        }
        if s == Status::Brn && (has_type(mon, FIRE) || a == ab::WATER_VEIL) {
            return false;
        }
        if s == Status::Frz && (has_type(mon, ICE) || a == ab::MAGMA_ARMOR || self.weather() == Weather::Sun) {
            return false;
        }
        if s == Status::Par && a == ab::LIMBER {
            return false;
        }
        !(s == Status::Slp && (a == ab::INSOMNIA || a == ab::VITAL_SPIRIT || (0..2).any(|i| self.mon(self.act(i)).vol.uproar)))
    }
    fn status(&mut self, r: R, s: Status, by: Option<R>) -> bool {
        if !self.can_status(r, s, by) {
            return false;
        }
        {
            let m = self.mon_mut(r);
            m.status = s;
            m.tox = 0;
        }
        if s == Status::Slp {
            let n = self.rnd(4) as i64 + 2;
            self.mon_mut(r).sleep = n;
        }
        if self.mon(r).ability == ab::SYNCHRONIZE && s != Status::Slp && s != Status::Frz {
            if let Some(b) = by {
                if b != r {
                    self.status(b, if s == Status::Tox { Status::Psn } else { s }, None);
                }
            }
        }
        self.berries();
        true
    }
    fn confuse(&mut self, r: R) -> bool {
        let m = self.mon(r);
        if m.hp <= 0 || m.vol.confused != 0 || m.vol.sub != 0 || m.ability == ab::OWN_TEMPO || self.sides[r.0].safeguard != 0 {
            return false;
        }
        let n = self.rnd(4) as i64 + 2;
        self.mon_mut(r).vol.confused = n;
        true
    }
    fn love(&mut self, r: R, by: R) -> bool {
        let (m, b) = (self.mon(r), self.mon(by));
        if m.gender == 0 || b.gender == 0 || m.gender == b.gender || m.vol.love || m.ability == ab::OBLIVIOUS {
            return false;
        }
        self.mon_mut(r).vol.love = true;
        true
    }
    fn cure_by_ability(&mut self, r: R) {
        let m = self.mon_mut(r);
        let cure = match m.ability {
            ab::LIMBER => m.status == Status::Par,
            ab::IMMUNITY => m.status == Status::Psn || m.status == Status::Tox,
            ab::INSOMNIA | ab::VITAL_SPIRIT => m.status == Status::Slp,
            ab::WATER_VEIL => m.status == Status::Brn,
            ab::MAGMA_ARMOR => m.status == Status::Frz,
            _ => false,
        };
        if cure {
            m.status = Status::None;
        }
    }
    fn stage(&mut self, r: R, stat: usize, n: i64, by: Option<R>) -> bool {
        let mist = self.sides[r.0].mist != 0;
        let m = self.mon_mut(r);
        if m.hp <= 0 {
            return false;
        }
        if n < 0 && by != Some(r) {
            if mist || m.vol.sub != 0 || m.ability == ab::CLEAR_BODY || m.ability == ab::WHITE_SMOKE {
                return false;
            }
            if (stat == ACC && m.ability == ab::KEEN_EYE) || (stat == ATK && m.ability == ab::HYPER_CUTTER) {
                return false;
            }
        }
        let now = (-6i64).max(6.min(m.stages[stat] + n));
        if now == m.stages[stat] {
            return false;
        }
        m.stages[stat] = now;
        if n < 0 && m.item == it::WHITE_HERB {
            m.item = 0;
            for x in m.stages.iter_mut() {
                *x = 0.max(*x);
            }
        }
        true
    }
    fn berries(&mut self) {
        for i in 0..2 {
            let r = self.act(i);
            let (item, hp, max, status, confused) = {
                let m = self.mon(r);
                (m.item, m.hp, m.max, m.status, m.vol.confused != 0)
            };
            if item == 0 || hp <= 0 {
                continue;
            }
            let eat = |b: &mut Battle| {
                b.sides[i].used_item = item;
                b.mon_mut(r).item = 0;
            };
            if (item == it::ORAN || item == it::SITRUS || (143..=147).contains(&item)) && (hp as f64) <= max as f64 / 2.0 {
                let n = if item == it::ORAN {
                    10
                } else if item == it::SITRUS {
                    30
                } else {
                    max / 8
                };
                self.heal(r, n);
                eat(self);
            } else if item == it::LUM && (status != Status::None || confused) {
                let m = self.mon_mut(r);
                m.status = Status::None;
                m.vol.confused = 0;
                eat(self);
            } else if cure_berry(item).is_some() && (Some(status) == cure_berry(item) || (item == 135 && status == Status::Tox)) {
                self.mon_mut(r).status = Status::None;
                eat(self);
            } else if item == it::PERSIM && confused {
                self.mon_mut(r).vol.confused = 0;
                eat(self);
            } else if let Some(stat) = pinch_berry(item) {
                if (hp as f64) <= max as f64 / 4.0 {
                    eat(self);
                    self.stage(r, stat, 1, Some(r));
                }
            }
        }
    }
    /// Cloud Nine and Air Lock switch the weather's effects off.
    pub fn weather(&self) -> Weather {
        if (0..2).any(|i| {
            let m = self.mon(self.act(i));
            m.hp > 0 && (m.ability == ab::CLOUD_NINE || m.ability == ab::AIR_LOCK)
        }) {
            Weather::None
        } else {
            self.weather
        }
    }
    pub fn field(&self) -> Field {
        Field { weather: self.weather(), badges: self.badges }
    }

    // ---------- moves ----------
    fn stop(&mut self, r: R) {
        let v = &mut self.mon_mut(r).vol;
        v.locked = None;
        v.charging = 0;
        v.away = Away::None;
        v.rollout = 0;
        v.uproar = false;
        v.last = 0xffff;
    }
    fn use_move(&mut self, i: usize, act: Act, first: bool) {
        let (id, slot) = match act {
            Act::Move { mv, slot, .. } => (mv, slot),
            _ => return,
        };
        let me = self.act(i);
        let foe = self.act(1 - i);
        let effect = self.data.m(id).effect;
        let power = self.data.m(id).power;
        if self.mon(me).vol.recharge {
            self.mon_mut(me).vol.recharge = false;
            return;
        }
        if self.mon(me).ability == ab::TRUANT {
            let v = &mut self.mon_mut(me).vol;
            v.loaf = !v.loaf;
            if !v.loaf {
                return;
            }
        }
        if self.mon(me).status == Status::Slp {
            let m = self.mon_mut(me);
            m.sleep -= if m.ability == ab::EARLY_BIRD { 2 } else { 1 };
            if m.sleep <= 0 {
                m.status = Status::None;
            } else if effect != 92 && effect != 97 {
                return self.stop(me);
            }
        }
        if self.mon(me).status == Status::Frz {
            if self.rnd(5) != 0 && effect != 125 {
                return self.stop(me);
            }
            self.mon_mut(me).status = Status::None;
        }
        if self.mon(me).vol.flinch {
            return self.stop(me);
        }
        if self.mon(me).vol.taunt != 0 && power == 0 {
            return self.stop(me);
        }
        if self.mon(me).vol.confused != 0 {
            self.mon_mut(me).vol.confused -= 1;
            if self.mon(me).vol.confused <= 0 {
                self.mon_mut(me).vol.confused = 0;
            } else if self.rnd(2) != 0 {
                let m = self.mon(me);
                let n = ((staged(m.stats[ATK], m.stages[ATK]) * 40 * ((2 * m.level) / 5 + 2)) / 1.max(staged(m.stats[DEF], m.stages[DEF]))) / 50 + 2;
                self.stop(me);
                let r = 100 - self.rnd(16) as i64;
                self.hurt(me, roll(n, r));
                return;
            }
        }
        if self.mon(me).status == Status::Par && self.rnd(4) == 0 {
            return self.stop(me);
        }
        if self.mon(me).vol.love && self.rnd(2) != 0 {
            return self.stop(me);
        }
        if self.mon(me).vol.focusing && self.mon(me).vol.hurt_truthy() {
            return self.stop(me);
        }
        if slot >= 0 {
            let pressure = self.mon(foe).hp > 0 && self.mon(foe).ability == ab::PRESSURE;
            let m = self.mon_mut(me);
            let s = slot as usize;
            m.pp[s] -= if pressure && m.pp[s] > 1 { 2 } else { 1 };
        }
        {
            let m = self.mon_mut(me);
            if m.item == it::CHOICE_BAND && id != STRUGGLE {
                m.vol.choice = id;
            }
            let v = &mut m.vol;
            v.last = id;
            v.bond = false;
            if effect != 81 {
                v.raging = false;
            }
            if effect != 117 {
                v.rollout = 0;
            }
            if effect != 119 {
                v.fury = 0;
            }
            if effect != 111 && effect != 116 {
                v.shield = 0;
            }
        }
        self.last_move = id;
        let f = self.field();
        self.perform(i, id, me, foe, f, first);
        if effect != 174 {
            self.mon_mut(me).vol.charged = false;
        }
    }

    fn perform(&mut self, i: usize, id: i64, me: R, foe: R, st: Field, first: bool) -> bool {
        let data = self.data;
        let mv = data.m(id);
        let e = mv.effect;
        if e == 83 {
            let pick = loop {
                let p = 1 + self.rnd(354) as i64;
                match data.mv(p) {
                    Some(m) if p != STRUGGLE && ![83, 89, 95, 97, 98, 111, 116, 144, 170, 172].contains(&m.effect) => break p,
                    _ => {}
                }
            };
            return self.perform(i, pick, me, foe, st, first);
        }
        if e == 97 {
            let can: Vec<i64> = self.mon(me).moves.iter().copied().filter(|&m| {
                let ef = data.m(m).effect;
                ![97, 26, 159, 170].contains(&ef) && !charges(ef)
            }).collect();
            if self.mon(me).status != Status::Slp || can.is_empty() {
                return false;
            }
            let k = self.rnd(can.len() as u32) as usize;
            return self.perform(i, can[k], me, foe, st, first);
        }
        if left_out(e) {
            return false;
        }
        if charges(e) && self.mon(me).vol.charging == 0 && !(e == 151 && st.weather == Weather::Sun) {
            let v = &mut self.mon_mut(me).vol;
            v.charging = id;
            if e == 155 {
                v.away = if id == 91 {
                    Away::Dig
                } else if id == 291 {
                    Away::Dive
                } else {
                    Away::Fly
                };
            }
            if e == 145 {
                self.stage(me, DEF, 1, Some(me));
            }
            return true;
        }
        {
            let v = &mut self.mon_mut(me).vol;
            v.charging = 0;
            v.away = Away::None;
        }
        self.mon_mut(foe).vol.landed = 0;
        let damaging = mv.power != 0 || fixed_effect(e);
        if damaging || status_move(e).is_some() || on_foe(e) || stage_move(e).map(|s| s[0].2 != 0).unwrap_or(false) {
            if self.mon(foe).hp <= 0 {
                return false;
            }
            let boom = |b: &mut Battle| {
                if e == 7 {
                    let hp = b.mon(me).hp;
                    b.hurt(me, hp);
                }
                false
            };
            if self.mon(foe).vol.protect && e != 28 {
                return boom(self);
            }
            let fa = self.mon(foe).vol.away;
            if fa != Away::None && away_hit(e) != fa && self.mon(me).vol.lock_on == 0 {
                return boom(self);
            }
            let why = if damaging || is_sound(id) || mv.ty == ELECTRIC { blocked(data, id, self.mon(me), self.mon(foe), &st) } else { Block::No };
            if why != Block::No {
                let who = if why == Block::Damp && self.mon(foe).ability != ab::DAMP { me } else { foe };
                self.show(who);
                if why == Block::Heal {
                    let n = self.mon(foe).max / 4;
                    self.heal(foe, n);
                }
                if why == Block::Fire {
                    self.mon_mut(foe).vol.flash_fire = true;
                }
                return false;
            }
            if e == 38 && (self.mon(foe).level > self.mon(me).level || self.mon(foe).ability == ab::STURDY) {
                return false;
            }
            let c = chance_to_hit(data, id, self.mon(me), self.mon(foe), &st);
            if c < 1.0 && (self.rnd(100) as f64) >= (c * 100.0).round() {
                {
                    let v = &mut self.mon_mut(me).vol;
                    v.rollout = 0;
                    v.fury = 0;
                    v.locked = None;
                }
                if e == 45 {
                    let base = base_damage(data, id, self.mon(me), self.mon(foe), self.walls(foe), &st, false);
                    let r = 100 - self.rnd(16) as i64;
                    let n = (self.mon(foe).max / 2).min(roll(base, r) / 2);
                    self.hurt(me, n);
                }
                return boom(self);
            }
        }
        let done = if damaging { self.attack(i, id, mv, me, foe, st, first) } else { self.support(i, id, mv, me, foe, st, first) };
        if done && self.act(1 - i) == foe {
            self.mon_mut(foe).vol.landed = id;
        }
        done
    }

    #[allow(clippy::too_many_arguments)]
    fn attack(&mut self, i: usize, id: i64, mv: &Move, me: R, foe: R, st: Field, first: bool) -> bool {
        let data = self.data;
        let e = mv.effect;
        {
            let (m, f) = (self.mon(me), self.mon(foe));
            if (e == 8 && f.status != Status::Slp) || (e == 92 && m.status != Status::Slp) || (e == 158 && m.vol.old) || (e == 161 && m.vol.stock == 0) {
                return false;
            }
        }
        if e == 148 {
            if self.sides[1 - i].future.is_some() {
                return false;
            }
            let mut a = self.mon(me).clone();
            a.types = [MYSTERY, MYSTERY];
            let mut d = self.mon(foe).clone();
            d.types = [MYSTERY, MYSTERY];
            d.ability = 0;
            let dmg = base_damage(data, id, &a, &d, self.walls(foe), &st, false);
            self.sides[1 - i].future = Some(Future { turns: 3, dmg });
            return true;
        }
        if e == 186 && (self.sides[1 - i].reflect != 0 || self.sides[1 - i].light_screen != 0) {
            self.sides[1 - i].reflect = 0;
            self.sides[1 - i].light_screen = 0;
        }
        if e == 126 {
            let r = self.rnd(100) as i64;
            let k = [5, 15, 35, 65, 85, 95, 100].iter().position(|&x| r < x).unwrap();
            self.mon_mut(me).vol.power = [10, 30, 50, 70, 90, 110, 150][k];
        }
        if e == 122 {
            let r = self.rnd(256) as i64;
            if r >= 204 {
                let n = self.mon(foe).max / 4;
                self.heal(foe, n);
                return true;
            }
            self.mon_mut(me).vol.power = if r < 102 {
                40
            } else if r < 178 {
                80
            } else {
                120
            };
        }
        let hits = if e == 29 {
            [2, 2, 2, 3, 3, 3, 4, 5][self.rnd(8) as usize]
        } else {
            let h = hits_of(e);
            if h != 0 {
                h
            } else {
                1
            }
        };
        let (mut total, mut landed, mut hit_sub, mut crit) = (0i64, 0i64, false, false);
        let mut k = 0;
        while k < hits && self.mon(foe).hp > 0 && self.mon(me).hp > 0 {
            if e == 104 {
                if k != 0 && !self.chance(mv.acc) {
                    break;
                }
                self.mon_mut(me).vol.power = 10 * (k + 1);
            }
            let fixed = fixed_damage(data, id, self.mon(me), self.mon(foe));
            let mut dmg;
            crit = fixed.is_none() && self.crit(me, foe, e);
            if e == 89 || e == 144 {
                let by = self.mon(me).vol.hurt_by;
                match by {
                    Some((d, phys)) if (e == 89) == phys && type_mod(data, mv.ty, self.mon(foe), false) != 0.0 => dmg = d * 2,
                    _ => return false,
                }
            } else if let Some((lo, hi)) = fixed {
                dmg = lo + if hi > lo { self.rnd((hi - lo + 1) as u32) as i64 } else { 0 };
            } else {
                dmg = base_damage(data, id, self.mon(me), self.mon(foe), self.walls(foe), &st, crit);
            }
            if fixed.is_none() && e != 161 {
                let r = 100 - self.rnd(16) as i64;
                dmg = roll(dmg, r);
            }
            if dmg <= 0 {
                self.mon_mut(me).vol.power = 0;
                if e == 7 {
                    let hp = self.mon(me).hp;
                    self.hurt(me, hp);
                }
                return false;
            }
            landed += 1;
            hit_sub = self.mon(foe).vol.sub != 0;
            if hit_sub {
                let fv = &mut self.mon_mut(foe).vol;
                total += fv.sub.min(dmg);
                fv.sub -= dmg;
                if fv.sub <= 0 {
                    fv.sub = 0;
                }
                k += 1;
                continue;
            }
            let (fhp, endure, fitem) = {
                let f = self.mon(foe);
                (f.hp, f.vol.endure, f.item)
            };
            if dmg >= fhp && (endure || e == 101 || (fitem == it::FOCUS_BAND && self.chance(10))) {
                dmg = fhp - 1;
            }
            dmg = dmg.min(self.mon(foe).hp);
            let fmax = self.mon(foe).max;
            self.mon_mut(foe).hp -= dmg;
            total += dmg;
            self.mon_mut(me).dealt += dmg as f64 / fmax as f64;
            let phys = e == 135 || is_physical(move_facts(mv, self.mon(me), self.mon(foe), &st).0);
            {
                let fv = &mut self.mon_mut(foe).vol;
                fv.hurt = fv.hurt.map(|h| h + dmg);
                fv.hurt_by = Some((dmg, phys));
            }
            if self.mon(foe).vol.raging && dmg != 0 {
                self.stage(foe, ATK, 1, Some(foe));
            }
            self.on_contact(mv, me, foe);
            k += 1;
        }
        let _ = (landed, crit);
        self.mon_mut(me).vol.power = 0;
        if self.mon(foe).hp > 0 && self.mon(foe).status == Status::Frz && mv.ty == FIRE && !hit_sub {
            self.mon_mut(foe).status = Status::None;
        }
        if e == 3 || (e == 8 && total != 0) {
            let n = 1.max(total / 2);
            if self.mon(foe).ability == ab::LIQUID_OOZE && e == 3 {
                self.hurt(me, n);
            } else {
                self.heal(me, n);
            }
        }
        if (e == 48 || e == 198) && self.mon(me).hp > 0 && (self.mon(me).ability != ab::ROCK_HEAD || id == STRUGGLE) {
            self.hurt(me, total / if e == 48 { 4 } else { 3 });
        }
        if self.mon(me).item == it::SHELL_BELL && total != 0 {
            self.heal(me, total / 8);
        }
        if e == 7 && self.mon(me).hp > 0 {
            let hp = self.mon(me).hp;
            self.hurt(me, hp);
        }
        if e == 80 {
            self.mon_mut(me).vol.recharge = true;
        }
        if e == 27 {
            if self.mon(me).vol.locked.is_none() {
                let t = self.rnd(2) as i64 + 2;
                self.mon_mut(me).vol.locked = Some((id, t));
            }
            let l = self.mon_mut(me).vol.locked.as_mut().unwrap();
            l.1 -= 1;
            if l.1 <= 0 {
                self.mon_mut(me).vol.locked = None;
                self.confuse(me);
            }
        }
        if e == 117 {
            let v = &mut self.mon_mut(me).vol;
            v.rollout += 1;
            v.locked = Some((id, 9));
            if v.rollout >= 5 {
                v.rollout = 0;
                v.locked = None;
            }
        }
        if e == 119 {
            self.mon_mut(me).vol.fury += 1;
        }
        if e == 159 {
            if self.mon(me).vol.locked.is_none() {
                let t = self.rnd(4) as i64 + 2;
                self.mon_mut(me).vol.locked = Some((id, t));
            }
            let v = &mut self.mon_mut(me).vol;
            v.uproar = true;
            let l = v.locked.as_mut().unwrap();
            l.1 -= 1;
            if l.1 <= 0 {
                v.locked = None;
                v.uproar = false;
            }
        }
        if e == 81 {
            self.mon_mut(me).vol.raging = true;
        }
        if e == 161 {
            self.mon_mut(me).vol.stock = 0;
        }
        if e == 182 {
            self.stage(me, ATK, -1, Some(me));
            self.stage(me, DEF, -1, Some(me));
        }
        if e == 204 {
            self.stage(me, SPA, -2, Some(me));
        }
        if e == 129 {
            self.sides[i].spikes = 0;
            let v = &mut self.mon_mut(me).vol;
            v.seeded = false;
            v.trap = 0;
        }
        if self.mon(foe).hp <= 0 {
            self.faint(foe);
            if self.mon(foe).vol.bond && self.mon(me).hp > 0 {
                let hp = self.mon(me).hp;
                self.hurt(me, hp);
            }
        } else if !hit_sub {
            self.side_effects(mv, me, foe, first);
        }
        true
    }

    fn crit(&mut self, me: R, foe: R, e: i64) -> bool {
        let f = self.mon(foe);
        if f.ability == ab::BATTLE_ARMOR || f.ability == ab::SHELL_ARMOR {
            return false;
        }
        let m = self.mon(me);
        let c = (if m.vol.focus { 2 } else { 0 })
            + (if e == 43 || e == 75 || e == 200 || e == 209 { 1 } else { 0 })
            + (if m.item == it::SCOPE_LENS { 1 } else { 0 })
            + (if (m.item == it::LUCKY_PUNCH && m.species == 113) || (m.item == it::STICK && m.species == 83) { 2 } else { 0 });
        self.rnd(CRIT[4.min(c) as usize]) == 0
    }
    fn on_contact(&mut self, mv: &Move, me: R, foe: R) {
        if mv.flags & 1 == 0 || self.mon(me).hp <= 0 {
            return;
        }
        let fab = self.mon(foe).ability;
        let status = match fab {
            ab::STATIC => Some(Status::Par),
            ab::FLAME_BODY => Some(Status::Brn),
            ab::POISON_POINT => Some(Status::Psn),
            _ => None,
        };
        if let Some(s) = status {
            if self.rnd(3) == 0 && self.status(me, s, Some(foe)) {
                self.show(foe);
            }
        } else if fab == ab::EFFECT_SPORE {
            if self.chance(10) {
                let s = [Status::Slp, Status::Psn, Status::Par][self.rnd(3) as usize];
                self.status(me, s, Some(foe));
            }
        } else if fab == ab::ROUGH_SKIN {
            self.show(foe);
            let n = self.mon(me).max / 16;
            self.hurt(me, n);
        } else if fab == ab::CUTE_CHARM && self.rnd(3) == 0 {
            self.love(me, foe);
        }
    }
    fn side_effects(&mut self, mv: &Move, me: R, foe: R, first: bool) {
        let e = mv.effect;
        let dust = self.mon(foe).ability == ab::SHIELD_DUST;
        let odds = (if mv.chance != 0 { mv.chance } else if e == 202 { 30 } else { 0 }) * (if self.mon(me).ability == ab::SERENE_GRACE { 2 } else { 1 });
        if e == 42 && self.mon(foe).vol.trap == 0 {
            let n = self.rnd(4) as i64 + 3;
            self.mon_mut(foe).vol.trap = n;
        }
        if let Some((s, n, target)) = hit_stage(e) {
            if !(target != 0 && dust) && self.chance(odds) {
                self.stage(if target != 0 { foe } else { me }, s, n, Some(me));
            }
        }
        if e == 140 && self.chance(odds) {
            for s in [ATK, DEF, SPE, SPA, SPD] {
                self.stage(me, s, 1, Some(me));
            }
        }
        if !dust {
            let status = if let Some(s) = hit_status(e) {
                Some(s)
            } else if e == 36 {
                Some([Status::Brn, Status::Frz, Status::Par][self.rnd(3) as usize])
            } else if e == 197 {
                Some(Status::Par)
            } else {
                None
            };
            if let Some(s) = status {
                if self.chance(odds) {
                    self.status(foe, s, Some(me));
                }
            }
            if e == 76 && self.chance(odds) {
                self.confuse(foe);
            }
            if first && self.mon(foe).ability != ab::INNER_FOCUS {
                let fl = if flinch(e) {
                    self.chance(if e == 158 { 100 } else { odds })
                } else {
                    self.mon(me).item == it::KINGS_ROCK && mv.flags & 32 != 0 && self.chance(10)
                };
                if fl {
                    self.mon_mut(foe).vol.flinch = true;
                }
            }
        }
        if e == 171 && self.mon(foe).status == Status::Par {
            self.mon_mut(foe).status = Status::None;
        }
        if e == 188 && self.mon(foe).item != 0 && self.mon(foe).ability != ab::STICKY_HOLD {
            self.mon_mut(foe).item = 0;
        }
        if e == 105 && self.mon(foe).item != 0 && self.mon(me).item == 0 && self.mon(foe).ability != ab::STICKY_HOLD {
            let item = self.mon(foe).item;
            self.mon_mut(me).item = item;
            self.mon_mut(foe).item = 0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn support(&mut self, i: usize, id: i64, mv: &Move, me: R, foe: R, st: Field, first: bool) -> bool {
        let e = mv.effect;
        if e != 28 && self.useless(id, me, foe) {
            return false;
        }
        if let Some(list) = stage_move(e) {
            if e == 108 {
                self.mon_mut(me).vol.minimized = true;
            }
            if e == 156 {
                self.mon_mut(me).vol.curl = true;
            }
            let mut any = false;
            for &(s, n, target) in list {
                any = self.stage(if target != 0 { foe } else { me }, s, n, Some(me)) || any;
            }
            return any;
        }
        if let Some(s) = status_move(e) {
            return self.status(foe, s, Some(me));
        }
        let shield = |b: &mut Battle, which: u8| -> bool {
            let side = &mut b.sides[i];
            let slot = match which {
                0 => &mut side.light_screen,
                1 => &mut side.reflect,
                2 => &mut side.safeguard,
                _ => &mut side.mist,
            };
            if *slot != 0 {
                return false;
            }
            *slot = 5;
            true
        };
        match e {
            25 => {
                for s in 0..2 {
                    let r = self.act(s);
                    self.mon_mut(r).stages = [0; 8];
                }
                true
            }
            28 => {
                let b = self.bench(1 - i);
                if b.is_empty() || self.mon(foe).ability == ab::SUCTION_CUPS || self.mon(foe).vol.ingrain {
                    return false;
                }
                let k = self.rnd(b.len() as u32) as usize;
                self.swap(1 - i, b[k], false);
                true
            }
            32 | 157 => {
                let n = self.mon(me).max / 2;
                self.heal(me, n)
            }
            132..=134 => {
                let max = self.mon(me).max;
                let n = match st.weather {
                    Weather::None => max / 2,
                    Weather::Sun => (max * 20) / 30,
                    _ => max / 4,
                };
                self.heal(me, n)
            }
            35 => shield(self, 0),
            65 => shield(self, 1),
            124 => shield(self, 2),
            46 => shield(self, 3),
            37 => {
                let m = self.mon(me);
                if m.ability == ab::INSOMNIA || m.ability == ab::VITAL_SPIRIT || m.status == Status::Slp {
                    return false;
                }
                let m = self.mon_mut(me);
                m.status = Status::Slp;
                m.sleep = 3;
                m.hp = m.max;
                self.berries();
                true
            }
            47 => {
                self.mon_mut(me).vol.focus = true;
                true
            }
            49 | 199 => self.confuse(foe),
            118 | 166 => {
                let a = self.stage(foe, if e == 118 { ATK } else { SPA }, if e == 118 { 2 } else { 1 }, Some(foe));
                let b = self.confuse(foe);
                a || b
            }
            57 => {
                if self.mon(foe).vol.sub != 0 {
                    return false;
                }
                let f = self.mon(foe).clone();
                let m = self.mon_mut(me);
                m.as_was = Some(Box::new(AsWas { moves: m.moves.clone(), pp: m.pp.clone(), stats: m.stats, species: m.species, weight: m.weight }));
                m.moves = f.moves.clone();
                m.pp = f.moves.iter().map(|_| 5).collect();
                let max = m.max;
                let mut stats = f.stats;
                stats[0] = max;
                m.stats = stats;
                m.species = f.species;
                m.weight = f.weight;
                m.types = f.types;
                m.ability = f.ability;
                m.stages = f.stages;
                true
            }
            79 => {
                let m = self.mon_mut(me);
                let n = m.max / 4;
                m.hp -= n;
                m.vol.sub = n;
                m.vol.trap = 0;
                true
            }
            84 => {
                self.mon_mut(foe).vol.seeded = true;
                true
            }
            90 => {
                let last = self.mon(foe).vol.last;
                let t = self.rnd(4) as i64 + 3;
                self.mon_mut(foe).vol.encore = Some((last, t));
                true
            }
            91 => {
                if self.mon(foe).vol.sub != 0 {
                    return false;
                }
                let n = (self.mon(me).hp + self.mon(foe).hp) / 2;
                let m = self.mon_mut(me);
                m.hp = m.max.min(n);
                let f = self.mon_mut(foe);
                f.hp = f.max.min(n);
                true
            }
            94 => {
                self.mon_mut(me).vol.lock_on = 2;
                true
            }
            98 => {
                self.mon_mut(me).vol.bond = true;
                true
            }
            102 => {
                for m in self.sides[i].mons.iter_mut() {
                    m.status = Status::None;
                }
                true
            }
            106 => {
                self.mon_mut(foe).vol.mean_look = true;
                true
            }
            107 => {
                self.mon_mut(foe).vol.nightmare = true;
                true
            }
            109 => {
                if has_type(self.mon(me), GHOST) {
                    if self.mon(foe).vol.curse {
                        return false;
                    }
                    self.mon_mut(foe).vol.curse = true;
                    let n = self.mon(me).max / 2;
                    self.hurt(me, n);
                    return true;
                }
                let a = self.stage(me, SPE, -1, Some(me));
                let b = self.stage(me, ATK, 1, Some(me));
                let c = self.stage(me, DEF, 1, Some(me));
                a || b || c
            }
            111 | 116 => {
                if !first || self.rnd(1 << 3.min(self.mon(me).vol.shield)) != 0 {
                    self.mon_mut(me).vol.shield = 0;
                    return false;
                }
                let v = &mut self.mon_mut(me).vol;
                v.shield += 1;
                if e == 111 {
                    v.protect = true;
                } else {
                    v.endure = true;
                }
                true
            }
            112 => {
                self.sides[1 - i].spikes += 1;
                true
            }
            113 => {
                self.mon_mut(foe).vol.foresight = true;
                true
            }
            114 => {
                for s in 0..2 {
                    let r = self.act(s);
                    let m = self.mon_mut(r);
                    if m.vol.perish == 0 && m.ability != ab::SOUNDPROOF {
                        m.vol.perish = 4;
                    }
                }
                true
            }
            115 | 136 | 137 | 164 => {
                self.weather = weather_move(e);
                self.wturns = 5;
                true
            }
            120 => self.love(foe, me),
            127 => {
                let n = self.next_mon(i);
                self.swap(i, n, true);
                true
            }
            142 => {
                let m = self.mon_mut(me);
                m.hp -= m.max / 2;
                m.stages[ATK] = 6;
                true
            }
            160 => {
                self.mon_mut(me).vol.stock += 1;
                true
            }
            162 => {
                let n = self.mon(me).vol.stock;
                self.mon_mut(me).vol.stock = 0;
                let h = self.mon(me).max / [0, 4, 2, 1][n as usize];
                self.heal(me, h)
            }
            165 => {
                self.mon_mut(foe).vol.torment = true;
                true
            }
            168 => {
                self.stage(foe, ATK, -2, Some(me));
                self.stage(foe, SPA, -2, Some(me));
                let hp = self.mon(me).hp;
                self.hurt(me, hp);
                true
            }
            174 => {
                self.mon_mut(me).vol.charged = true;
                true
            }
            175 => {
                self.mon_mut(foe).vol.taunt = 2;
                true
            }
            179 => {
                if self.sides[i].wish != 0 {
                    return false;
                }
                self.sides[i].wish = 2;
                true
            }
            181 => {
                self.mon_mut(me).vol.ingrain = true;
                true
            }
            187 => {
                self.mon_mut(foe).vol.yawn = 2;
                true
            }
            193 => {
                self.mon_mut(me).status = Status::None;
                true
            }
            201 => {
                self.mon_mut(me).vol.mud_sport = true;
                true
            }
            210 => {
                self.mon_mut(me).vol.water_sport = true;
                true
            }
            _ => false,
        }
    }

    fn end_turn(&mut self) {
        for s in self.sides.iter_mut() {
            for k in [&mut s.reflect, &mut s.light_screen, &mut s.safeguard, &mut s.mist] {
                if *k != 0 {
                    *k -= 1;
                }
            }
        }
        for i in 0..2 {
            if self.sides[i].wish != 0 {
                self.sides[i].wish -= 1;
                if self.sides[i].wish == 0 {
                    let r = self.act(i);
                    let n = self.mon(r).max / 2;
                    self.heal(r, n);
                }
            }
        }
        if self.weather != Weather::None {
            if self.wturns < FOREVER {
                self.wturns -= 1;
            }
            if self.wturns <= 0 {
                self.weather = Weather::None;
            }
        }
        let w = self.weather();
        let st = self.st();
        let order = if speed_of(self.mon(self.act(0)), &st) >= speed_of(self.mon(self.act(1)), &st) { [0, 1] } else { [1, 0] };
        if w == Weather::Sand || w == Weather::Hail {
            for &i in &order {
                let r = self.act(i);
                let m = self.mon(r);
                if m.hp <= 0 || m.vol.away == Away::Dig || m.vol.away == Away::Dive {
                    continue;
                }
                let safe = if w == Weather::Hail {
                    has_type(m, ICE)
                } else {
                    has_type(m, ROCK) || has_type(m, GROUND) || has_type(m, STEEL) || m.ability == ab::SAND_VEIL
                };
                if !safe {
                    let n = m.max / 16;
                    self.hurt(r, n);
                }
            }
        }
        for &i in &order {
            let r = self.act(i);
            let foe = self.act(1 - i);
            if self.mon(r).hp <= 0 {
                continue;
            }
            let part = |b: &Battle, n: i64| b.mon(r).max / n;
            for step in 0..14 {
                match step {
                    0 => {
                        if self.mon(r).vol.ingrain {
                            let n = part(self, 16);
                            self.heal(r, n);
                        }
                    }
                    1 => {
                        if self.mon(r).ability == ab::RAIN_DISH && w == Weather::Rain {
                            let n = part(self, 16);
                            self.heal(r, n);
                        }
                    }
                    2 => {
                        if self.mon(r).ability == ab::SHED_SKIN && self.mon(r).status != Status::None && self.rnd(3) == 0 {
                            self.mon_mut(r).status = Status::None;
                        }
                    }
                    3 => {
                        if self.mon(r).ability == ab::SPEED_BOOST && self.mon(r).vol.here {
                            self.stage(r, SPE, 1, Some(r));
                        }
                    }
                    4 => {
                        if self.mon(r).item == it::LEFTOVERS {
                            let n = part(self, 16);
                            self.heal(r, n);
                        }
                    }
                    5 => {
                        if self.mon(r).vol.seeded && self.mon(foe).hp > 0 {
                            let n = part(self, 8);
                            let n = self.hurt(r, n);
                            if self.mon(r).ability == ab::LIQUID_OOZE {
                                self.hurt(foe, n);
                            } else {
                                self.heal(foe, n);
                            }
                        }
                    }
                    6 => {
                        if self.mon(r).status == Status::Psn {
                            let n = part(self, 8);
                            self.hurt(r, n);
                        }
                    }
                    7 => {
                        if self.mon(r).status == Status::Tox {
                            let base = 1.max(part(self, 16));
                            let m = self.mon_mut(r);
                            m.tox = 15.min(m.tox + 1);
                            let n = base * m.tox;
                            self.hurt(r, n);
                        }
                    }
                    8 => {
                        if self.mon(r).status == Status::Brn {
                            let n = part(self, 8);
                            self.hurt(r, n);
                        }
                    }
                    9 => {
                        if self.mon(r).vol.nightmare {
                            if self.mon(r).status == Status::Slp {
                                let n = part(self, 4);
                                self.hurt(r, n);
                            } else {
                                self.mon_mut(r).vol.nightmare = false;
                            }
                        }
                    }
                    10 => {
                        if self.mon(r).vol.curse {
                            let n = part(self, 4);
                            self.hurt(r, n);
                        }
                    }
                    11 => {
                        if self.mon(r).vol.trap != 0 {
                            self.mon_mut(r).vol.trap -= 1;
                            if self.mon(r).vol.trap <= 0 {
                                self.mon_mut(r).vol.trap = 0;
                            } else {
                                let n = part(self, 16);
                                self.hurt(r, n);
                            }
                        }
                    }
                    12 => {
                        if self.mon(r).vol.yawn != 0 {
                            self.mon_mut(r).vol.yawn -= 1;
                            if self.mon(r).vol.yawn <= 0 {
                                self.mon_mut(r).vol.yawn = 0;
                                self.status(r, Status::Slp, None);
                            }
                        }
                    }
                    _ => {
                        if self.mon(r).vol.perish != 0 {
                            self.mon_mut(r).vol.perish -= 1;
                            if self.mon(r).vol.perish <= 0 {
                                let hp = self.mon(r).hp;
                                self.hurt(r, hp);
                            }
                        }
                    }
                }
                if self.mon(r).hp <= 0 {
                    break;
                }
            }
            let v = &mut self.mon_mut(r).vol;
            if v.taunt != 0 {
                v.taunt -= 1;
                if v.taunt <= 0 {
                    v.taunt = 0;
                }
            }
            if let Some(en) = v.encore.as_mut() {
                en.1 -= 1;
                if en.1 <= 0 {
                    v.encore = None;
                }
            }
            if v.lock_on != 0 {
                v.lock_on -= 1;
                if v.lock_on <= 0 {
                    v.lock_on = 0;
                }
            }
        }
        for i in 0..2 {
            let r = self.act(i);
            if let Some(f) = self.sides[i].future.as_mut() {
                f.turns -= 1;
                if f.turns <= 0 {
                    let dmg = f.dmg;
                    self.sides[i].future = None;
                    if self.mon(r).hp > 0 {
                        let roll_r = 100 - self.rnd(16) as i64;
                        self.hurt(r, roll(dmg, roll_r));
                    }
                }
            }
        }
        self.berries();
        for i in 0..2 {
            let r = self.act(i);
            let v = &mut self.mon_mut(r).vol;
            v.old = v.here;
            v.here = true;
        }
    }

    fn use_item(&mut self, i: usize, item: i64, slot: usize) {
        let r = self.act(i);
        self.sides[i].items[slot] = 0;
        let h = heal_item(item);
        if h != 0 {
            self.heal(r, h);
        }
        if let Some(stat) = x_item(item) {
            self.stage(r, stat, 1, Some(r));
        } else if item == 73 {
            self.sides[i].mist = 5;
        } else if item == 74 {
            self.mon_mut(r).vol.focus = true;
        } else if item == 19 || h == 0 {
            let m = self.mon_mut(r);
            m.status = Status::None;
            m.vol.confused = 0;
        }
    }

    // ---------- choosing ----------
    /// Moves a Pokémon may pick: (move, slot, forced).
    pub fn options(&self, i: usize) -> Vec<(i64, i64, bool)> {
        let m = self.mon(self.act(i));
        let v = &m.vol;
        let forced = if v.recharge {
            v.last
        } else if v.charging != 0 {
            v.charging
        } else {
            v.locked.map(|l| l.0).unwrap_or(0)
        };
        if forced != 0 {
            return vec![(forced, -1, true)];
        }
        let mut out: Vec<(i64, i64, bool)> = m.moves.iter().enumerate().filter(|(k, _)| m.pp[*k] > 0).map(|(k, &mv)| (mv, k as i64, false)).collect();
        if let Some((eid, _)) = v.encore {
            let same: Vec<_> = out.iter().copied().filter(|o| o.0 == eid).collect();
            if !same.is_empty() {
                out = same;
            }
        }
        if v.choice != 0 && m.item == it::CHOICE_BAND {
            out.retain(|o| o.0 == v.choice);
        }
        if v.taunt != 0 {
            out.retain(|o| self.data.m(o.0).power != 0);
        }
        if v.torment {
            out.retain(|o| o.0 != v.last);
        }
        if out.is_empty() {
            vec![(STRUGGLE, -1, false)]
        } else {
            out
        }
    }
    fn choose(&mut self, i: usize) -> Act {
        if i == 1 {
            ai::choose(self)
        } else {
            self.player_choice()
        }
    }

    /// Whether a move can't do anything right now (the game's "bad move" check).
    pub fn useless(&self, id: i64, me: R, foe: R) -> bool {
        let data = self.data;
        let mv = data.m(id);
        let e = mv.effect;
        let st = self.field();
        let (m, f) = (self.mon(me), self.mon(foe));
        let (v, fv) = (&m.vol, &f.vol);
        let side = &self.sides[me.0];
        let fside = &self.sides[foe.0];
        if left_out(e) || e == 85 || e == 153 {
            return true;
        }
        let others = |s: &Side, r: R| s.mons.iter().enumerate().any(|(k, x)| k != r.1 && x.hp > 0);
        if mv.power != 0 || (fixed_effect(e) && e != 89 && e != 144) {
            if (e == 8 && f.status != Status::Slp) || (e == 92 && m.status != Status::Slp) || (e == 158 && v.old) || (e == 161 && v.stock == 0) || (e == 148 && fside.future.is_some()) {
                return true;
            }
            if e == 101 && f.hp <= 1 {
                return true;
            }
            if blocked(data, id, m, f, &st) != Block::No {
                return true;
            }
            return match fixed_damage(data, id, m, f) {
                Some((_, hi)) => hi <= 0,
                None => base_damage(data, id, m, f, self.walls(foe), &st, false) <= 0,
            };
        }
        if let Some(list) = stage_move(e) {
            return list.iter().all(|&(s, n, target)| {
                let (x, xs) = if target != 0 { (f, fside) } else { (m, side) };
                let a = x.ability;
                if target != 0 && (x.vol.sub != 0 || xs.mist != 0 || a == ab::CLEAR_BODY || a == ab::WHITE_SMOKE || (s == ATK && a == ab::HYPER_CUTTER) || (s == ACC && a == ab::KEEN_EYE)) {
                    return true;
                }
                if target != 0 && is_sound(id) && a == ab::SOUNDPROOF {
                    return true;
                }
                if n > 0 {
                    x.stages[s] >= 6
                } else {
                    x.stages[s] <= -6
                }
            });
        }
        if let Some(s) = status_move(e) {
            return !self.can_status(foe, s, Some(me)) || (e == 67 && mv.ty == ELECTRIC && type_mod(data, ELECTRIC, f, false) == 0.0) || (is_sound(id) && f.ability == ab::SOUNDPROOF);
        }
        match e {
            32 | 37 | 132 | 133 | 134 | 157 => m.hp >= m.max,
            35 => side.light_screen != 0,
            65 => side.reflect != 0,
            124 => side.safeguard != 0,
            46 => side.mist != 0,
            47 => v.focus,
            49 | 199 => fv.confused != 0 || fv.sub != 0 || f.ability == ab::OWN_TEMPO || fside.safeguard != 0,
            79 => v.sub != 0 || m.hp <= m.max / 4 || m.max < 4,
            84 => fv.seeded || fv.sub != 0 || has_type(f, GRASS),
            28 => !others(fside, foe),
            90 => fv.encore.is_some() || data.mv(fv.last).is_none(),
            97 => m.status != Status::Slp,
            102 => !side.mons.iter().any(|x| x.status != Status::None),
            106 => fv.mean_look,
            107 => f.status != Status::Slp || fv.nightmare,
            112 => fside.spikes >= 3 || !others(fside, foe),
            113 => fv.foresight || !(has_type(f, GHOST) || f.stages[EVA] > 0),
            114 => fv.perish != 0,
            115 | 136 | 137 | 164 => self.weather == weather_move(e),
            120 => fv.love || m.gender == 0 || f.gender == 0 || m.gender == f.gender || f.ability == ab::OBLIVIOUS,
            127 => !others(side, me),
            142 => (m.hp as f64) <= m.max as f64 / 2.0 || m.stages[ATK] >= 6,
            160 => v.stock >= 3,
            162 => v.stock == 0 || m.hp >= m.max,
            165 => fv.torment,
            175 => fv.taunt != 0,
            181 => v.ingrain,
            187 => fv.yawn != 0 || !self.can_status(foe, Status::Slp, Some(me)),
            193 => !matches!(m.status, Status::Brn | Status::Psn | Status::Tox | Status::Par),
            _ => false,
        }
    }

    fn player_choice(&mut self) -> Act {
        let data = self.data;
        let me = self.act(0);
        let foe = self.act(1);
        let st = self.field();
        let opts = self.options(0);
        if opts[0].2 {
            return Act::Move { mv: opts[0].0, slot: opts[0].1, forced: true };
        }
        let eff = |id: i64| data.m(id).effect;
        struct O {
            mv: i64,
            slot: i64,
            dmg: f64,
            hit: f64,
        }
        let (m, f) = (self.mon(me), self.mon(foe));
        let fw = self.walls(foe);
        let mine: Vec<O> = opts
            .iter()
            .map(|&(mv, slot, _)| O {
                mv,
                slot,
                dmg: if self.useless(mv, me, foe) { 0.0 } else { expected(data, mv, m, f, fw, &st) },
                hit: chance_to_hit(data, mv, m, f, &st),
            })
            .collect();
        let pick = |o: &O| Act::Move { mv: o.mv, slot: o.slot, forced: false };
        let threat = self.threat(foe, me, &st);
        let quicker = speed_of(m, &st) > speed_of(f, &st);
        let mut best = 0;
        for k in 1..mine.len() {
            if mine[k].dmg > mine[best].dmg {
                best = k;
            }
        }
        let least = |o: &O| match fixed_damage(data, o.mv, m, f) {
            Some((lo, _)) => lo,
            None => roll(base_damage(data, o.mv, m, f, fw, &st, false), 85),
        };
        let kills: Vec<usize> = (0..mine.len())
            .filter(|&k| {
                let o = &mine[k];
                let e = eff(o.mv);
                o.dmg > 0.0 && e != 7 && e != 101 && !charges(e) && e != 148 && least(o) >= f.hp
            })
            .collect();
        if !kills.is_empty() {
            let fast: Vec<usize> = if !quicker && threat >= m.hp as f64 { kills.iter().copied().filter(|&k| data.m(mine[k].mv).prio > 0).collect() } else { vec![] };
            let from = if !fast.is_empty() { fast } else { kills };
            let mut top = from[0];
            for &k in &from[1..] {
                if mine[k].hit > mine[top].hit {
                    top = k;
                }
            }
            return pick(&mine[top]);
        }
        let my_turns = if mine[best].dmg != 0.0 { (f.hp as f64 / mine[best].dmg).ceil() } else { 99.0 };
        let foe_turns = if threat != 0.0 { (m.hp as f64 / threat).ceil() } else { 99.0 };
        let bench = self.bench(0);
        if !bench.is_empty()
            && self.can_switch(0)
            && self.turn - self.sides[0].switched > 2
            && (my_turns > foe_turns - (if quicker { 0.0 } else { 1.0 }) || m.vol.perish == 1)
        {
            let race = |b: &Battle, x: R, taken: f64| {
                let xm = b.mon(x);
                let out = b.threat(x, foe, &st);
                let hit = b.threat(foe, x, &st);
                if out != 0.0 {
                    ((xm.hp as f64 - taken * hit) / 1f64.max(hit)) / (f.hp as f64 / out)
                } else {
                    0.0
                }
            };
            let mut to: Option<usize> = None;
            let mut top = 1.2f64.max(race(self, me, 0.0) * 1.6);
            for &k in &bench {
                let x = (0, k);
                let score = if self.threat(foe, x, &st) * 2.0 < self.mon(x).hp as f64 { race(self, x, 1.0) } else { 0.0 };
                if score > top {
                    top = score;
                    to = Some(k);
                }
            }
            if let Some(k) = to {
                self.sides[0].switched = self.turn;
                return Act::Switch(k);
            }
        }
        if foe_turns >= 3.0 && my_turns >= 3.0 && fine(m) >= 0.5 {
            let can: Vec<usize> = (0..mine.len()).filter(|&k| data.m(mine[k].mv).power == 0 && !fixed_effect(eff(mine[k].mv)) && !self.useless(mine[k].mv, me, foe)).collect();
            let helps = |o: &O| {
                let stat = stage_move(eff(o.mv)).unwrap()[0].0;
                m.stages[stat] < 2 && m.moves.iter().any(|&x| data.m(x).power != 0 && is_physical(data.m(x).ty) == (stat == ATK))
            };
            let find = |p: &dyn Fn(&O) -> bool| can.iter().copied().find(|&k| p(&mine[k]));
            let choice = find(&|o| eff(o.mv) == 1 && o.hit >= 0.55)
                .or_else(|| find(&|o| eff(o.mv) == 167 && f.stats[ATK] > f.stats[SPA]))
                .or_else(|| find(&|o| eff(o.mv) == 67 && !quicker && o.hit >= 0.7))
                .or_else(|| find(&|o| (eff(o.mv) == 33 || eff(o.mv) == 84) && my_turns >= 5.0))
                .or_else(|| find(&|o| foe_turns >= 4.0 && [10, 50, 53, 208, 211, 212].contains(&eff(o.mv)) && helps(o)));
            if let Some(k) = choice {
                return pick(&mine[k]);
            }
        }
        if let Some(k) = (0..mine.len()).find(|&k| heals(eff(mine[k].mv))) {
            if fine(m) < 0.5 && threat < m.max as f64 * 0.45 && foe_turns <= 2.0 {
                return pick(&mine[k]);
            }
        }
        if mine[best].dmg > 0.0 {
            if eff(mine[best].mv) == 7 && fine(m) > 0.35 {
                let mut other: Option<usize> = None;
                for k in 0..mine.len() {
                    if k != best && mine[k].dmg > 0.0 && other.map(|o| mine[k].dmg > mine[o].dmg).unwrap_or(true) {
                        other = Some(k);
                    }
                }
                if let Some(k) = other {
                    return pick(&mine[k]);
                }
            }
            return pick(&mine[best]);
        }
        if let Some(k) = (0..mine.len()).find(|&k| !self.useless(mine[k].mv, me, foe)) {
            return pick(&mine[k]);
        }
        let k = self.rnd(mine.len() as u32) as usize;
        pick(&mine[k])
    }
    /// The most damage one Pokémon can expect to do to another in a turn.
    pub fn threat(&self, a: R, b: R, st: &Field) -> f64 {
        let (am, bm) = (self.mon(a), self.mon(b));
        let w = self.walls(b);
        let mut top = 0f64;
        for k in 0..am.moves.len() {
            if am.pp[k] > 0 {
                top = top.max(expected(self.data, am.moves[k], am, bm, w, st));
            }
        }
        top
    }
    pub fn next_mon(&mut self, i: usize) -> usize {
        let bench = self.bench(i);
        if bench.len() == 1 {
            return bench[0];
        }
        if i == 1 {
            return ai::next(self);
        }
        let foe = self.act(1);
        let st = self.field();
        let fhp = self.mon(foe).hp;
        let score = |b: &Battle, k: usize| {
            let x = (0, k);
            let m = b.mon(x);
            1f64.min(b.threat(x, foe, &st) / 1f64.max(fhp as f64))
                - 2f64.min(b.threat(foe, x, &st) / m.hp as f64) * (if speed_of(m, &st) > speed_of(b.mon(foe), &st) { 0.6 } else { 1.0 })
        };
        let mut top = bench[0];
        let mut ts = score(self, top);
        for &k in &bench[1..] {
            let s = score(self, k);
            if s > ts {
                top = k;
                ts = s;
            }
        }
        top
    }
}

// ---------- many battles ----------
#[derive(Default, Debug, serde::Serialize)]
pub struct MonStats {
    pub alive: f64,
    pub kos: f64,
    pub dealt: f64,
}
#[derive(Default, Debug, serde::Serialize)]
pub struct WinRate {
    pub n: i64,
    pub wins: i64,
    pub left: f64,
    pub turns: f64,
    pub drawn: i64,
    pub mons: Vec<MonStats>,
}

pub fn win_rate(data: &Data, mine: &[MonSpec], theirs: &TrainerSpec, n: i64, seed: u32, badges: i64) -> WinRate {
    let my: Vec<Mon> = mine.iter().map(|m| make_mon(data, m)).collect();
    let th: Vec<Mon> = theirs.mons.iter().map(|m| make_mon(data, m)).collect();
    let items = theirs.items.clone().unwrap_or_default();
    let ai = theirs.ai.unwrap_or(7);
    let mut out = WinRate { n, mons: my.iter().map(|_| MonStats::default()).collect(), ..Default::default() };
    let (mut left, mut turns) = (0i64, 0i64);
    for k in 0..n {
        let s = seed.wrapping_add((k as u32).wrapping_mul(7919));
        let mut b = Battle::new(data, &my, &th, s, badges, ai, &items);
        let r = b.run(300);
        if r.win {
            out.wins += 1;
            left += r.left[0] as i64;
        }
        turns += r.turns;
        if r.drawn {
            out.drawn += 1;
        }
        for (i, m) in b.sides[0].mons.iter().enumerate() {
            out.mons[i].alive += if m.hp > 0 { 1.0 } else { 0.0 };
            out.mons[i].kos += m.kos as f64;
            out.mons[i].dealt += m.dealt;
        }
    }
    out.left = if out.wins != 0 { left as f64 / out.wins as f64 } else { 0.0 };
    out.turns = turns as f64 / n as f64;
    for m in out.mons.iter_mut() {
        m.alive /= n as f64;
        m.kos /= n as f64;
        m.dealt /= n as f64;
    }
    out
}

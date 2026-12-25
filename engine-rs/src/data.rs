//! The game data the engine reads: the JSON of /api/{rom}/battle (research/data/<rom>/battle.json).
//! Only what battles need; everything else in the file is ignored.

use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Debug, Deserialize)]
pub struct Move {
    pub effect: i64,
    pub power: i64,
    #[serde(rename = "type")]
    pub ty: i64,
    pub acc: i64,
    pub pp: i64,
    pub chance: i64,
    pub prio: i64,
    pub flags: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Species {
    pub stats: Vec<i64>,
    pub types: Vec<i64>,
    pub abilities: Vec<i64>,
    pub gender: i64,
    #[serde(default)]
    pub weight: i64,
}

/// One command of a trainer-AI script: [op, a, c, d, e], where a may be a list.
#[derive(Clone, Debug, Default)]
pub struct Cmd {
    pub op: i64,
    pub a: Option<i64>,
    pub list: Option<Vec<i64>>,
    pub c: Option<i64>,
    pub d: Option<i64>,
    pub e: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Ai {
    pub start: Vec<i64>,
    pub code: Vec<Cmd>,
    pub kanto: bool,
    pub no_move: [i64; 3],
}

pub struct Data {
    moves: Vec<Option<Move>>,
    species: Vec<Option<Species>>,
    pub chart: Vec<(i64, i64, i64)>,
    pub holds: HashMap<i64, i64>,
    pub ai: Option<Ai>,
}

#[derive(Deserialize)]
struct Raw {
    moves: HashMap<String, Move>,
    species: HashMap<String, Species>,
    chart: Vec<(i64, i64, i64)>,
    #[serde(default)]
    holds: HashMap<String, i64>,
    #[serde(default)]
    ai: Option<Value>,
}

fn num(v: Option<&Value>) -> Option<i64> {
    v.and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64)))
}

impl Data {
    pub fn from_json(text: &str) -> Result<Data, String> {
        let raw: Raw = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut moves = vec![None; 0x10000];
        for (k, m) in raw.moves {
            let id: usize = k.parse().map_err(|_| format!("move id {k}"))?;
            if id < moves.len() {
                moves[id] = Some(m);
            }
        }
        let top = raw.species.keys().filter_map(|k| k.parse::<usize>().ok()).max().unwrap_or(0);
        let mut species = vec![None; top + 1];
        for (k, s) in raw.species {
            let id: usize = k.parse().map_err(|_| format!("species id {k}"))?;
            species[id] = Some(s);
        }
        let holds = raw.holds.into_iter().filter_map(|(k, v)| k.parse().ok().map(|k| (k, v))).collect();
        let ai = match raw.ai {
            Some(Value::Object(o)) => {
                let start = o.get("start").and_then(|s| s.as_array()).map(|a| a.iter().map(|x| num(Some(x)).unwrap_or(-1)).collect()).unwrap_or_default();
                let code = o
                    .get("code")
                    .and_then(|s| s.as_array())
                    .map(|a| {
                        a.iter()
                            .map(|c| {
                                let c = c.as_array().cloned().unwrap_or_default();
                                let (a, list) = match c.get(1) {
                                    Some(Value::Array(l)) => (None, Some(l.iter().filter_map(|x| num(Some(x))).collect())),
                                    other => (num(other), None),
                                };
                                Cmd { op: num(c.first()).unwrap_or(-1), a, list, c: num(c.get(2)), d: num(c.get(3)), e: num(c.get(4)) }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let kanto = o.get("kanto").and_then(|k| k.as_bool()).unwrap_or(false);
                let nm: Vec<i64> = o.get("noMove").and_then(|s| s.as_array()).map(|a| a.iter().map(|x| num(Some(x)).unwrap_or(0)).collect()).unwrap_or_default();
                Some(Ai { start, code, kanto, no_move: [nm.first().copied().unwrap_or(0), nm.get(1).copied().unwrap_or(0), nm.get(2).copied().unwrap_or(0)] })
            }
            _ => None,
        };
        Ok(Data { moves, species, chart: raw.chart, holds, ai })
    }

    /// `data.moves[id]`, which is undefined for 0, 0xffff and anything past the last move.
    #[inline]
    pub fn mv(&self, id: i64) -> Option<&Move> {
        if id < 0 {
            return None;
        }
        self.moves.get(id as usize).and_then(|m| m.as_ref())
    }
    #[inline]
    pub fn m(&self, id: i64) -> &Move {
        self.mv(id).expect("unknown move")
    }
    #[inline]
    pub fn species(&self, id: i64) -> &Species {
        self.species.get(id as usize).and_then(|s| s.as_ref()).expect("unknown species")
    }
}

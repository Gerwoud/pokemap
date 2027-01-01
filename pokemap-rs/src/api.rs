//! The games the visitor chose and the answers to /api/...: the same JSON and pictures as
//! backend/web/routes.py and library.py, for the games the Rust engine reads (Red to Emerald, and
//! Platinum, HeartGold, SoulSilver, Black and White).
//! A request it doesn't answer yet comes back as NotPorted, and the page asks Python instead.

use serde_json::{json, Value};

use crate::ds::game::DsGame;
use crate::gb1::game::Gb1Game;
use crate::gba::game::GbaGame;
use crate::gbc::game::GbcGame;

/// A game the Rust engine reads.
pub enum Engine {
    Gb1(Gb1Game),
    Gbc(GbcGame),
    Gba(GbaGame),
    Ds(Box<DsGame>),
}

impl Engine {
    fn summary(&self, id: &str, file: &str, counterpart: Option<&str>) -> Value {
        match self {
            Engine::Gb1(g) => g.summary(id, file, counterpart),
            Engine::Gbc(g) => g.summary(id, file, counterpart),
            Engine::Gba(g) => g.summary(id, file, counterpart),
            Engine::Ds(g) => g.summary(id, file, counterpart),
        }
    }
    fn answer(&mut self, parts: &[&str], query: &str) -> Option<Reply> {
        match self {
            Engine::Gb1(g) => g.answer(parts, query),
            Engine::Gbc(g) => g.answer(parts, query),
            Engine::Gba(g) => g.answer(parts, query),
            Engine::Ds(g) => g.answer(parts, query),
        }
    }
    fn code(&self) -> &str {
        match self {
            Engine::Gb1(g) => g.rom.code,
            Engine::Gbc(g) => g.rom.code,
            Engine::Gba(g) => &g.rom.code,
            Engine::Ds(g) => g.code(),
        }
    }
}

pub enum Reply {
    Json(Value),
    Png(Vec<u8>),
    Wav(Vec<u8>),
    NotFound(String),
    NotPorted,
    /// The reader gave up: something in this game isn't where it should be.
    Broken,
}

pub struct Game {
    pub id: String,
    pub file: String,
    pub inner: Engine,
}

#[derive(Default)]
pub struct Library {
    pub games: Vec<Game>,
}

/// The game's id: its file name without the extension, lower case, runs of other characters as "-".
pub fn rom_id(file: &str) -> String {
    let stem = file.rsplit_once('.').map(|(s, _)| s).unwrap_or(file).to_lowercase();
    let mut out = String::new();
    let mut dash = false;
    for c in stem.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
    }
    let id = out.trim_matches('-');
    if id.is_empty() { "game".into() } else { id.into() } // a name without Latin letters
}

impl Library {
    /// Read a game file; false if it isn't one the Rust engine reads (or has it already).
    pub fn add(&mut self, file: &str, data: Vec<u8>) -> bool {
        if self.games.iter().any(|g| g.file == file) {
            return false;
        }
        let base = rom_id(file);
        let id = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|id| self.games.iter().all(|g| g.id != *id)).unwrap();
        let read = if crate::gb1::rom::known(&data) {
            Gb1Game::new(data).map(Engine::Gb1)
        } else if crate::gbc::rom::known(&data) {
            GbcGame::new(data).map(Engine::Gbc)
        } else if data.len() >= 0xB0 && matches!(&data[0xAC..0xAF], b"BPR" | b"BPG" | b"BPE" | b"AXV" | b"AXP") {
            GbaGame::new(data).map(Engine::Gba)
        } else if crate::ds::nds::known(&data) {
            DsGame::new(data).map(|g| Engine::Ds(Box::new(g)))
        } else {
            return false;
        };
        match read {
            Ok(inner) => {
                self.games.push(Game { id, file: file.to_string(), inner });
                true
            }
            Err(_) => false,
        }
    }

    /// The other version of the same game, if loaded (Red <-> Blue, Gold <-> Silver): web/library.py.
    fn counterpart(&self, g: &Game) -> Option<&str> {
        let code = g.inner.code();
        let (head, tail) = code.split_at(code.len().min(3));
        let other = match head {
            "RED" => "BLU",
            "BLU" => "RED",
            "AAU" => "AAX",
            "AAX" => "AAU",
            "BPR" => "BPG",
            "BPG" => "BPR",
            "AXV" => "AXP",
            "AXP" => "AXV",
            "IPK" => "IPG",
            "IPG" => "IPK",
            "IRB" => "IRA",
            "IRA" => "IRB",
            _ => return None,
        };
        self.games.iter().find(|o| {
            let c = o.inner.code();
            c.len() >= 3 && &c[..3] == other && &c[3..] == tail
        }).map(|o| o.id.as_str())
    }

    pub fn roms(&self) -> Value {
        json!({"roms": self.games.iter().map(|g| g.inner.summary(&g.id, &g.file, self.counterpart(g))).collect::<Vec<_>>(), "errors": []})
    }

    /// `path` is what follows "api/", with its query ("?c=...") if any.
    pub fn answer(&mut self, path: &str) -> Reply {
        let (path, query) = path.split_once('?').map(|(p, q)| (p, q)).unwrap_or((path, ""));
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        if parts == ["roms"] {
            return Reply::Json(self.roms());
        }
        if parts == ["engine"] {
            // the static site's question, not the server's API: which games Rust answers in full
            let complete: Vec<&str> = self.games.iter().filter(|g| matches!(g.inner, Engine::Gb1(_) | Engine::Gbc(_) | Engine::Gba(_) | Engine::Ds(_))).map(|g| g.id.as_str()).collect();
            return Reply::Json(json!({"complete": complete}));
        }
        if parts == ["writer"] {
            return Reply::Json(json!({"model": null})); // the story's writer is a model on the server
        }
        let Some(g) = parts.first().and_then(|id| self.games.iter_mut().find(|g| g.id == *id)) else {
            return Reply::NotFound("unknown rom".into());
        };
        g.inner.answer(&parts[1..], query).unwrap_or(Reply::NotPorted)
    }
}

/// A reply as bytes: status (2 bytes, little end first), kind (0 JSON, 1 PNG, 2 WAV), then the body.
pub fn pack(reply: Reply) -> Vec<u8> {
    let (status, kind, body): (u16, u8, Vec<u8>) = match reply {
        Reply::Json(v) => (200, 0, serde_json::to_vec(&v).unwrap()),
        Reply::Png(b) => (200, 1, b),
        Reply::Wav(b) => (200, 2, b),
        Reply::NotFound(msg) => (404, 0, serde_json::to_vec(&json!({"error": msg})).unwrap()),
        Reply::Broken => (500, 0, b"{\"error\":\"this part of the game could not be read\"}".to_vec()),
        Reply::NotPorted => (501, 0, b"{\"error\":\"not in the Rust engine yet\"}".to_vec()),
    };
    let mut out = Vec::with_capacity(body.len() + 3);
    out.extend_from_slice(&status.to_le_bytes());
    out.push(kind);
    out.extend_from_slice(&body);
    out
}

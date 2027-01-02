//! Where Black and White, and Black 2 and White 2, keep their files: the same kinds of data, mostly
//! in archives with another number and in other text files.

/// The archives and text files of one pair of games.
pub struct Files5 {
    /// Black 2 and White 2.
    pub second: bool,
    // ---- archives ----
    pub texts: &'static str,
    pub script_texts: &'static str,
    pub scripts: &'static str,
    pub headers: &'static str,
    pub wild: &'static str,
    pub icons: &'static str,
    pub pictures: &'static str,
    pub personal: &'static str,
    pub learnsets: &'static str,
    pub evolutions: &'static str,
    pub egg_moves: &'static str,
    pub babies: &'static str,
    pub moves: &'static str,
    pub items: &'static str,
    pub item_icons: &'static str,
    pub sprite_table: &'static str,
    pub sprites: &'static str,
    pub trainers: &'static str,
    pub parties: &'static str,
    pub trainer_pics: &'static str,
    pub talk_table: &'static str,
    /// What each shop sells; the first pair has it in its code.
    pub shops: &'static str,
    // ---- files in `texts` ----
    pub species: usize,
    pub item_names: usize,
    pub item_texts: usize,
    pub move_names: usize,
    pub move_texts: usize,
    pub abilities: usize,
    pub types: usize,
    pub categories: usize,
    /// The Pokédex's entries: Black's and White's (the second pair share theirs).
    pub entries: [usize; 2],
    pub trainer_names: usize,
    pub trainer_classes: usize,
    pub trainer_talk: usize,
}

const BW: Files5 = Files5 {
    second: false,
    texts: "a/0/0/2", script_texts: "a/0/0/3", scripts: "a/0/5/7", headers: "a/0/1/2", wild: "a/1/2/6", icons: "a/0/0/7", pictures: "a/0/0/4",
    personal: "a/0/1/6", learnsets: "a/0/1/8", evolutions: "a/0/1/9", egg_moves: "a/1/2/3", babies: "a/0/2/0", moves: "a/0/2/1",
    items: "a/0/2/4", item_icons: "a/0/2/5", sprite_table: "a/0/4/8", sprites: "a/0/4/9",
    trainers: "a/0/9/2", parties: "a/0/9/3", trainer_pics: "a/0/7/2", talk_table: "a/0/9/0", shops: "",
    species: 70, item_names: 54, item_texts: 53, move_names: 203, move_texts: 202, abilities: 182, types: 199, categories: 260, entries: [236, 235],
    trainer_names: 190, trainer_classes: 191, trainer_talk: 189,
};

const BW2: Files5 = Files5 {
    second: true,
    scripts: "a/0/5/6", wild: "a/1/2/7", egg_moves: "a/1/2/4", sprite_table: "a/0/4/7", sprites: "a/0/4/8",
    trainers: "a/0/9/1", parties: "a/0/9/2", trainer_pics: "a/0/7/1", talk_table: "a/0/8/9", shops: "a/2/8/2",
    species: 90, item_names: 64, item_texts: 63, move_names: 403, move_texts: 402, abilities: 374, types: 398, categories: 464, entries: [442, 442],
    trainer_names: 382, trainer_classes: 383, trainer_talk: 381,
    ..BW
};

/// None for a game of another generation, or in another language.
pub fn files(code: &str) -> Option<&'static Files5> {
    match code {
        "IRBO" | "IRAO" => Some(&BW),
        "IREO" | "IRDO" => Some(&BW2),
        _ => None,
    }
}

/// Black or Black 2, which have their own version of some texts.
pub fn black(code: &str) -> bool {
    matches!(code, "IRBO" | "IREO")
}

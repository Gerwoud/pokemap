//! Move and ability names as they read (a port of unjoin in backend/common/names.py).

/// The cartridges fit a move or ability into 12 letters by running words together
/// ("POISONPOWDER", "COMPOUNDEYES"); these get back the space or hyphen they lost.
const JOINED: &[(&str, &str)] = &[
    ("ancientpower", "Ancient Power"), ("bubblebeam", "Bubble Beam"), ("conversion2", "Conversion 2"),
    ("doubleslap", "Double Slap"), ("dragonbreath", "Dragon Breath"), ("dynamicpunch", "Dynamic Punch"),
    ("extremespeed", "Extreme Speed"), ("featherdance", "Feather Dance"), ("grasswhistle", "Grass Whistle"),
    ("poisonpowder", "Poison Powder"), ("selfdestruct", "Self-Destruct"), ("smellingsalt", "Smelling Salt"),
    ("softboiled", "Soft-Boiled"), ("solarbeam", "Solar Beam"), ("sonicboom", "Sonic Boom"),
    ("thunderpunch", "Thunder Punch"), ("thundershock", "Thunder Shock"), ("vicegrip", "Vice Grip"),
    ("compoundeyes", "Compound Eyes"), ("lightningrod", "Lightning Rod"),
];

/// "Poisonpowder" -> "Poison Powder", "Will-o-wisp" -> "Will-O-Wisp".
pub fn unjoin(name: &str) -> String {
    let lower = name.to_lowercase();
    let name = JOINED.iter().find(|(k, _)| *k == lower).map(|(_, v)| *v).unwrap_or(name);
    let mut out = String::with_capacity(name.len());
    let mut after_hyphen = false;
    for c in name.chars() {
        out.push(if after_hyphen && c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c });
        after_hyphen = c == '-';
    }
    out
}

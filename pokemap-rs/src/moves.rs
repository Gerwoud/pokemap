//! What every generation says the same way about a move (a port of backend/common/moves.py).

/// Before the DS games a move's type decides whether it hits with Attack or Special Attack.
const PHYSICAL_TYPES: [&str; 9] = ["Normal", "Fighting", "Flying", "Poison", "Ground", "Rock", "Bug", "Ghost", "Steel"];

/// "Physical", "Special", or "Status" for a move that does no damage itself.
pub fn category(type_name: &str, power: i64) -> &'static str {
    if power == 0 {
        "Status"
    } else if PHYSICAL_TYPES.contains(&type_name) {
        "Physical"
    } else {
        "Special"
    }
}

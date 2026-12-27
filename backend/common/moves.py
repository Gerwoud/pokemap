"""What every generation says the same way about a move."""
from __future__ import annotations

# Before the DS games a move's type decides whether it hits with Attack or Special Attack.
PHYSICAL_TYPES = {"Normal", "Fighting", "Flying", "Poison", "Ground", "Rock", "Bug", "Ghost", "Steel"}


def category(type_name: str, power: int) -> str:
    """"Physical", "Special", or "Status" for a move that does no damage itself."""
    if not power:
        return "Status"
    return "Physical" if type_name in PHYSICAL_TYPES else "Special"

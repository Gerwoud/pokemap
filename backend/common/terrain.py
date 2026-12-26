"""The terrain overlay every generation draws: walls, water and grass tinted, and an arrow on each
ledge for the way you jump. A generation says which steps are which; this paints them."""
from __future__ import annotations

import numpy as np

PX = 8  # overlay pixels per step, enough for a ledge arrow
COLORS = {  # RGBA
    "blocked": (220, 60, 60, 95),
    "water": (60, 150, 255, 120),
    "grass": (90, 220, 90, 110),
    "ledge": (255, 210, 60, 200),
}


def arrow(direction: str) -> np.ndarray:
    """PX x PX bool mask of a small triangle pointing in `direction`."""
    a = np.zeros((PX, PX), dtype=bool)
    for i in range(PX // 2):  # rows of a downward triangle, widest at the top
        a[2 + i, 1 + i:PX - 1 - i] = True
    return {"down": a, "up": a[::-1], "right": a.T, "left": a.T[:, ::-1]}[direction]


def paint(blocked: np.ndarray, water: np.ndarray, grass: np.ndarray, ledges) -> np.ndarray:
    """An overlay PX pixels a step: `blocked`, `water` and `grass` are (h, w) bool masks, `ledges`
    (y, x, direction) for each ledge, direction "up", "down", "left" or "right"."""
    h, w = blocked.shape
    out = np.zeros((h, w, 4), dtype=np.uint8)
    out[blocked] = COLORS["blocked"]
    out[water & ~blocked] = COLORS["water"]
    out[grass & ~blocked] = COLORS["grass"]
    big = out.repeat(PX, axis=0).repeat(PX, axis=1)
    masks = {}
    for y, x, direction in ledges:
        mask = masks.setdefault(direction, arrow(direction))
        tile = big[y * PX:(y + 1) * PX, x * PX:(x + 1) * PX]
        tile[:] = (0, 0, 0, 0)
        tile[mask] = COLORS["ledge"]
    return big

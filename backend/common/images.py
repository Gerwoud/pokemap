"""Small picture helpers every generation uses."""
from __future__ import annotations

import numpy as np


def outside(blank: np.ndarray) -> np.ndarray:
    """The blank pixels joined to the picture's edge."""
    seen = np.zeros_like(blank)
    seen[0], seen[-1], seen[:, 0], seen[:, -1] = blank[0], blank[-1], blank[:, 0], blank[:, -1]
    while True:
        grow = seen.copy()
        grow[1:] |= seen[:-1]
        grow[:-1] |= seen[1:]
        grow[:, 1:] |= seen[:, :-1]
        grow[:, :-1] |= seen[:, 1:]
        grow &= blank
        if (grow == seen).all():
            return seen
        seen = grow

"""A small software rasterizer for DS map models, seen from above (optionally at an angle).

The camera looks straight down: x goes right, z goes down the image and y (height) decides
which surface is seen. Opaque triangles are drawn with a height buffer; translucent ones
(water, shadows) are blended over them afterwards, lowest first.
"""
from __future__ import annotations

import numpy as np


def _wrap(c: np.ndarray, size: int, repeat: int, flip: int) -> np.ndarray:
    c = np.floor(c).astype(np.int64)
    if not repeat:
        return np.clip(c, 0, size - 1)
    if flip:
        m = np.mod(c, size * 2)
        return np.where(m >= size, size * 2 - 1 - m, m)
    return np.mod(c, size)


class Canvas:
    def __init__(self, w: int, h: int, x0: float, z0: float, scale: float = 1.0, tilt: float = 0.0):
        """An image of w x h pixels whose top-left pixel is at world (x0, z0) on the ground.
        tilt > 0 views from the south at an angle: a point at height y moves up tilt * y."""
        self.w, self.h, self.x0, self.z0, self.scale, self.tilt = w, h, x0, z0, scale, tilt
        self.rgb = np.zeros((h, w, 3), dtype=np.float32)
        self.height = np.full((h, w), -np.inf, dtype=np.float32)
        self.cover = np.zeros((h, w), dtype=bool)
        self.translucent: list = []
        self.measure = False  # only keep how high up the canvas anything is drawn, in `highest`
        self.highest = np.inf

    def draw(self, pos: np.ndarray, uv: np.ndarray, col: np.ndarray, tex: np.ndarray | None,
             repeat=(1, 1), flip=(0, 0), alpha: float = 1.0, tint=(1.0, 1.0, 1.0)):
        """Triangles: pos (n,3,3) world units, uv (n,3,2) texels, col (n,3,3) vertex colours."""
        if len(pos) == 0:
            return
        # Keep only triangles that reach the canvas.
        px = (pos[..., 0] - self.x0) * self.scale
        pz = (pos[..., 2] - self.tilt * pos[..., 1] - self.z0) * self.scale
        on = (px.max(1) > 0) & (px.min(1) < self.w) & (pz.max(1) > 0) & (pz.min(1) < self.h)
        if not on.any():
            return
        if not on.all():
            pos, uv, col = pos[on], uv[on], col[on]
        if alpha < 0.99 or (tex is not None and ((tex[..., 3] > 0) & (tex[..., 3] < 250)).mean() > 0.2):
            if self.tilt:
                # See-through upright faces (light shafts, shadow volumes) were edge-on from
                # straight above; seen at an angle they only leave pale streaks.
                n = np.cross(pos[:, 1] - pos[:, 0], pos[:, 2] - pos[:, 0])
                flat = np.abs(n[:, 1]) > 0.8 * np.linalg.norm(n, axis=1)
                if not flat.any():
                    return
                pos, uv, col = pos[flat], uv[flat], col[flat]
            if self.measure:
                self._measure(pos)
                return
            self.translucent.append((pos, uv, col, tex, repeat, flip, alpha, tint))
            return
        if self.measure:
            self._measure(pos)
            return
        self._raster(pos, uv, col, tex, repeat, flip, alpha, tint, blend=False)

    def _measure(self, pos: np.ndarray) -> None:
        pz = (pos[..., 2] - self.tilt * pos[..., 1] - self.z0) * self.scale
        self.highest = min(self.highest, float(pz.min()))

    def finish(self) -> np.ndarray:
        for args in sorted(self.translucent, key=lambda a: float(a[0][..., 1].mean())):
            self._raster(*args, blend=True)
        self.translucent.clear()
        out = np.zeros((self.h, self.w, 4), dtype=np.uint8)
        out[..., :3] = np.clip(self.rgb, 0, 255).astype(np.uint8)
        out[..., 3] = np.where(self.cover, 255, 0)
        return out

    def _raster(self, pos, uv, col, tex, repeat, flip, alpha, tint, blend: bool):
        s = self.scale
        px = (pos[..., 0] - self.x0) * s
        pz = (pos[..., 2] - self.tilt * pos[..., 1] - self.z0) * s
        py = pos[..., 1]
        th, tw = (tex.shape[0], tex.shape[1]) if tex is not None else (1, 1)
        tint = np.asarray(tint, dtype=np.float32)
        for i in range(len(pos)):
            x, z = px[i], pz[i]
            ax, ay, bx, by, cx, cy = x[0], z[0], x[1], z[1], x[2], z[2]
            area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
            if abs(area) < 1e-6:
                continue  # a wall seen edge-on from above
            xa, xb = max(int(np.floor(x.min())), 0), min(int(np.ceil(x.max())), self.w)
            za, zb = max(int(np.floor(z.min())), 0), min(int(np.ceil(z.max())), self.h)
            if xa >= xb or za >= zb:
                continue
            gx, gz = np.meshgrid(np.arange(xa, xb) + 0.5, np.arange(za, zb) + 0.5)
            w0 = ((bx - gx) * (cy - gz) - (by - gz) * (cx - gx)) / area
            w1 = ((cx - gx) * (ay - gz) - (cy - gz) * (ax - gx)) / area
            w2 = 1 - w0 - w1
            inside = (w0 >= -1e-4) & (w1 >= -1e-4) & (w2 >= -1e-4)
            if not inside.any():
                continue
            hgt = w0 * py[i, 0] + w1 * py[i, 1] + w2 * py[i, 2]
            region = (slice(za, zb), slice(xa, xb))
            # Strictly higher wins, like the DS depth test: on a tie the first polygon drawn stays.
            vis = inside & ((hgt >= self.height[region] - 0.01) if blend else (hgt > self.height[region] + 1e-3))
            if not vis.any():
                continue
            if tex is not None:
                u = w0 * uv[i, 0, 0] + w1 * uv[i, 1, 0] + w2 * uv[i, 2, 0]
                v = w0 * uv[i, 0, 1] + w1 * uv[i, 1, 1] + w2 * uv[i, 2, 1]
                tu = _wrap(u[vis], tw, repeat[0], flip[0])
                tv = _wrap(v[vis], th, repeat[1], flip[1])
                texel = tex[tv, tu].astype(np.float32)
                a = texel[:, 3] / 255 * alpha
                rgb = texel[:, :3]
            else:
                a = np.full(int(vis.sum()), alpha, dtype=np.float32)
                rgb = np.full((len(a), 3), 255, dtype=np.float32)
            vc = (w0[vis, None] * col[i, 0] + w1[vis, None] * col[i, 1] + w2[vis, None] * col[i, 2]).astype(np.float32)
            rgb = rgb * vc * tint
            sub_rgb, sub_h, sub_c = self.rgb[region], self.height[region], self.cover[region]
            if blend:
                keep = a > 0.02
                idx = np.nonzero(vis)
                idx = (idx[0][keep], idx[1][keep])
                a, rgb = a[keep, None], rgb[keep]
                base = np.where(sub_c[idx][:, None], sub_rgb[idx], rgb)
                sub_rgb[idx] = base * (1 - a) + rgb * a
                sub_c[idx] = True
            else:
                keep = a >= 0.5
                idx = np.nonzero(vis)
                idx = (idx[0][keep], idx[1][keep])
                sub_rgb[idx] = rgb[keep]
                sub_h[idx] = hgt[vis][keep]
                sub_c[idx] = True


GAP = 192  # the most pixels a raised filler cell's edge can leave open: 0.7 x 8 units x 32 steps


def close_gaps(img: np.ndarray, below: bool) -> None:
    """Where a raised filler cell meets lower ground the tilted view leaves an empty strip
    under the filler's edge (the game has no side wall there, and never shows it). Fill each
    short empty run in a column with the ground just below it, else (when there is a cell
    below, `below`) the edge above it."""
    h = img.shape[0]
    empty = img[..., 3] == 0
    for x in np.nonzero(empty.any(0) & ~empty.all(0))[0]:
        col = empty[:, x]
        y = 0
        while y < h:
            if not col[y]:
                y += 1
                continue
            end = y
            while end < h and col[end]:
                end += 1
            if y > 0 and end - y <= GAP and (end < h or below):  # open above or at the map's edge: left alone
                img[y:end, x] = img[end, x] if end < h else img[y - 1, x]
            y = end

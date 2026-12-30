"""Nitro 3D models (NSBMD) and textures (NSBTX/TEX0), as used by the DS Pokémon games.

A model is a list of shapes, each a GPU display list of vertices, texture coordinates and
colours, drawn with a material that names a texture and palette. Map models in D/P/Pt keep
their textures in a separate NSBTX per area.
"""
from __future__ import annotations

import struct

import numpy as np


def _u16(d, o):
    return struct.unpack_from("<H", d, o)[0]


def _u32(d, o):
    return struct.unpack_from("<I", d, o)[0]


def nitro_dict(d: bytes, o: int) -> list[tuple[str, bytes]]:
    """A Nitro name dictionary: [(name, data)] in order."""
    n = d[o + 1]
    if n == 0:
        return []
    p = o + _u16(d, o + 6)  # skip the lookup tree
    unit = _u16(d, p)
    p += 4
    names = p + unit * n
    return [(d[names + i * 16:names + i * 16 + 16].split(b"\0")[0].decode("latin-1"),
             d[p + i * unit:p + (i + 1) * unit]) for i in range(n)]


def blocks(d: bytes) -> dict[str, int]:
    """Block offsets of a Nitro file (BMD0/BTX0): {'MDL0': off, 'TEX0': off}."""
    n = _u16(d, 0x0E)
    out = {}
    for i in range(n):
        o = _u32(d, 0x10 + i * 4)
        out[d[o:o + 4].decode("latin-1")] = o
    return out


def bgr555(v: np.ndarray) -> np.ndarray:
    v = v.astype(np.uint16)
    r, g, b = v & 31, (v >> 5) & 31, (v >> 10) & 31
    return (np.stack([r, g, b], -1) * 255 // 31).astype(np.uint8)


# ---------------------------------------------------------------- textures
class TexSet:
    """The textures and palettes of a TEX0 block, decoded to RGBA on demand."""

    def __init__(self, d: bytes, o: int):
        self.d, self.o = d, o
        self.tex_data = o + _u32(d, o + 0x14)
        self.comp_data = o + _u32(d, o + 0x24)
        self.comp_info = o + _u32(d, o + 0x28)
        self.pal_data = o + _u32(d, o + 0x38)
        self.textures = {name: struct.unpack("<II", v) for name, v in nitro_dict(d, o + _u16(d, o + 0x0E))}
        self.palettes = {name: _u16(v, 0) for name, v in nitro_dict(d, o + _u32(d, o + 0x34))}
        self.cache: dict[tuple[str, str | None], np.ndarray | None] = {}

    def rgba(self, tex: str, pal: str | None) -> np.ndarray | None:
        key = (tex, pal)
        if key not in self.cache:
            try:
                self.cache[key] = self._decode(tex, pal)
            except (KeyError, IndexError, ValueError, struct.error):
                self.cache[key] = None
        return self.cache[key]

    def _palette(self, pal: str | None, n: int) -> np.ndarray:
        if pal is None or pal not in self.palettes:
            raise KeyError(pal)
        off = self.pal_data + self.palettes[pal] * 8
        raw = np.frombuffer(self.d, dtype="<u2", count=n, offset=off) if off + n * 2 <= len(self.d) else \
            np.frombuffer(self.d[off:off + n * 2].ljust(n * 2, b"\0"), dtype="<u2")
        return bgr555(raw)

    def _decode(self, tex: str, pal: str | None) -> np.ndarray | None:
        p, _extra = self.textures[tex]
        fmt = (p >> 26) & 7
        w, h = 8 << ((p >> 20) & 7), 8 << ((p >> 23) & 7)
        off = (p & 0xFFFF) << 3
        transp0 = bool(p & (1 << 29))
        d, n = self.d, w * h
        out = np.zeros((h, w, 4), dtype=np.uint8)
        if fmt == 7:  # direct colour
            v = np.frombuffer(d, dtype="<u2", count=n, offset=self.tex_data + off)
            out[..., :3] = bgr555(v).reshape(h, w, 3)
            out[..., 3] = np.where(v & 0x8000, 255, 0).reshape(h, w)
            return out
        if fmt == 5:  # 4x4 compressed blocks
            return self._decode_4x4(off, w, h, pal)
        bits = {1: 8, 2: 2, 3: 4, 4: 8, 6: 8}.get(fmt)
        if bits is None:
            return None
        raw = np.frombuffer(d, dtype=np.uint8, count=n * bits // 8, offset=self.tex_data + off)
        if bits == 8:
            idx = raw
        else:
            per = 8 // bits
            idx = np.stack([(raw >> (bits * k)) & ((1 << bits) - 1) for k in range(per)], -1).reshape(-1)
        alpha = np.full(n, 255, dtype=np.uint8)
        if fmt == 1:  # A3I5
            alpha = ((idx >> 5) * 255 // 7).astype(np.uint8)
            idx = idx & 31
            colors = self._palette(pal, 32)
        elif fmt == 6:  # A5I3
            alpha = ((idx >> 3) * 255 // 31).astype(np.uint8)
            idx = idx & 7
            colors = self._palette(pal, 8)
        else:
            colors = self._palette(pal, 1 << bits)
            if transp0:
                alpha = np.where(idx == 0, 0, 255).astype(np.uint8)
        out[..., :3] = colors[idx].reshape(h, w, 3)
        out[..., 3] = alpha.reshape(h, w)
        return out

    def _decode_4x4(self, off: int, w: int, h: int, pal: str | None) -> np.ndarray:
        d = self.d
        bw, bh = w // 4, h // 4
        nb = bw * bh
        texels = np.frombuffer(d, dtype="<u4", count=nb, offset=self.comp_data + off)
        info = np.frombuffer(d, dtype="<u2", count=nb, offset=self.comp_info + off // 2)
        if pal is None or pal not in self.palettes:
            raise KeyError(pal)
        pbase = self.pal_data + self.palettes[pal] * 8
        pal_all = np.frombuffer(d[pbase:pbase + 0x10000].ljust(0x10000, b"\0"), dtype="<u2")
        po = (info & 0x3FFF).astype(np.int64) * 2
        mode = info >> 14
        c = np.stack([bgr555(pal_all[np.minimum(po + k, len(pal_all) - 1)]).astype(np.int32) for k in range(4)], 1)
        a = np.full((nb, 4), 255, dtype=np.int32)
        m1 = mode == 1
        c[m1, 2] = (c[m1, 0] + c[m1, 1]) // 2
        m3 = mode == 3
        c[m3, 2] = (c[m3, 0] * 5 + c[m3, 1] * 3) // 8
        c[m3, 3] = (c[m3, 0] * 3 + c[m3, 1] * 5) // 8
        a[(mode == 0) | m1, 3] = 0
        sel = np.stack([(texels >> (2 * k)) & 3 for k in range(16)], 1).astype(np.int64)  # (nb, 16)
        rows = np.arange(nb)[:, None]
        rgb = c[rows, sel]  # (nb, 16, 3)
        al = a[rows, sel]
        img = np.dstack([rgb, al[..., None]]).astype(np.uint8).reshape(bh, bw, 4, 4, 4)
        return img.transpose(0, 2, 1, 3, 4).reshape(h, w, 4)


def load_texset(d: bytes) -> TexSet | None:
    b = blocks(d)
    return TexSet(d, b["TEX0"]) if "TEX0" in b else None


# ---------------------------------------------------------------- models
GX_PARAMS = {0x00: 0, 0x10: 1, 0x11: 0, 0x12: 1, 0x13: 1, 0x14: 1, 0x15: 0, 0x16: 16, 0x17: 12, 0x18: 16,
             0x19: 12, 0x1A: 9, 0x1B: 3, 0x1C: 3, 0x20: 1, 0x21: 1, 0x22: 1, 0x23: 2, 0x24: 1, 0x25: 1,
             0x26: 1, 0x27: 1, 0x28: 1, 0x29: 1, 0x2A: 1, 0x2B: 1, 0x30: 1, 0x31: 1, 0x32: 1, 0x33: 1,
             0x34: 32, 0x40: 1, 0x41: 0, 0x50: 1, 0x60: 1, 0x70: 3, 0x71: 2, 0x72: 1}


def _s(v: int, bits: int) -> int:
    return v - (1 << bits) if v & (1 << (bits - 1)) else v


class Material:
    def __init__(self, name: str, poly_attr: int, tex_params: int, diffuse: tuple, ambient: tuple,
                 dif_as_color: bool):
        self.name = name
        # With bit 15 of DIF_AMB set the diffuse colour is the vertex colour until COLOR says otherwise.
        # Lit from straight above, a surface shows its diffuse plus ambient colour.
        self.color = tuple(min(1.0, (c + a) / 255) for c, a in zip(diffuse, ambient)) if dif_as_color \
            else (1.0, 1.0, 1.0)
        self.alpha = ((poly_attr >> 16) & 31) / 31 if poly_attr else 1.0
        # With a light on, each NORMAL command lights the vertex: its colour is then the lit
        # colour, whatever COLOR said before (the Ruins of Alph's paving sets black first).
        self.lit = bool(poly_attr & 15)
        self.repeat = ((tex_params >> 16) & 1, (tex_params >> 17) & 1)
        self.flip = ((tex_params >> 18) & 1, (tex_params >> 19) & 1)
        self.diffuse = diffuse
        self.tex: str | None = None
        self.pal: str | None = None


class Model:
    """One model of an NSBMD: triangles per material, in model units (1.0 = 4096 raw)."""

    def __init__(self, d: bytes, mdl_off: int, model_off: int):
        self.d = d
        m = model_off
        sbc = m + _u32(d, m + 4)
        mats = m + _u32(d, m + 8)
        shps = m + _u32(d, m + 12)
        self.pos_scale = struct.unpack_from("<i", d, m + 0x1C)[0] / 4096
        self.nodes = self._nodes(m + 0x40)
        self.materials = self._materials(mats)
        self.shapes = [(name, shps + _u32(v, 0)) for name, v in nitro_dict(d, shps)]
        self.draws = self._sbc(sbc, mats)  # [(material index, shape index, node index)]

    def _nodes(self, o: int) -> list[np.ndarray]:
        d = self.d
        out = []
        for _name, v in nitro_dict(d, o):
            p = o + _u32(v, 0)
            flags = _u16(d, p)
            m = np.eye(4)
            q = p + 4
            t = np.zeros(3)
            if not flags & 1:
                t = np.array(struct.unpack_from("<3i", d, q)) / 4096
                q += 12
            r = np.eye(3)
            if not flags & 2 and not flags & 8:
                m0 = struct.unpack_from("<h", d, p + 2)[0] / 4096
                vals = [m0] + [x / 4096 for x in struct.unpack_from("<8h", d, q)]
                r = np.array(vals).reshape(3, 3)
                q += 16
            elif flags & 8:  # pivot-compressed rotation
                a, b = (x / 4096 for x in struct.unpack_from("<2h", d, q))
                q += 4
                piv, neg = (flags >> 4) & 15, (flags >> 8) & 15
                one = -1 if neg & 1 else 1
                bb = -b if neg & 4 else b
                bb2 = -bb if neg & 8 else bb
                rows = {0: [[one, 0, 0], [0, a, bb], [0, b, bb2]]}  # only the common pivots
                r = np.array(rows.get(piv, np.eye(3)), dtype=float)
            s = np.ones(3)
            if not flags & 4:
                s = np.array(struct.unpack_from("<3i", d, q)) / 4096
            m[:3, :3] = r.T * s  # DS matrices are row-vector, scale applies first
            m[:3, 3] = t
            out.append(m)
        return out

    def _materials(self, o: int) -> list[Material]:
        d = self.d
        tex_dict, pal_dict = _u16(d, o), _u16(d, o + 2)
        out = []
        for name, v in nitro_dict(d, o + 4):
            p = o + _u32(v, 0)
            dif_amb, _spe, poly_attr, _mask, tex_params = struct.unpack_from("<5I", d, p + 4)
            dif = tuple(int(c) for c in bgr555(np.array([dif_amb & 0x7FFF]))[0])
            amb = tuple(int(c) for c in bgr555(np.array([(dif_amb >> 16) & 0x7FFF]))[0])
            out.append(Material(name, poly_attr, tex_params, dif, amb, bool(dif_amb & 0x8000)))
        for which, off in (("tex", tex_dict), ("pal", pal_dict)):
            for name, v in nitro_dict(d, o + off):
                lst, cnt = _u16(v, 0), v[2]
                for k in range(cnt):
                    mi = d[o + lst + k]
                    if mi < len(out):
                        setattr(out[mi], which, name)
        return out

    def _sbc(self, o: int, mats: int) -> list[tuple[int, int, int]]:
        d = self.d
        draws, mat, node = [], 0, 0
        size = {0x00: 1, 0x01: 1, 0x02: 3, 0x03: 2, 0x04: 2, 0x24: 2, 0x44: 2, 0x05: 2, 0x06: 4, 0x26: 5,
                0x46: 5, 0x66: 6, 0x07: 2, 0x47: 3, 0x08: 2, 0x48: 3, 0x0B: 1, 0x2B: 1, 0x0C: 3, 0x0D: 3}
        while o < mats:
            c = d[o]
            if c == 0x01:
                break
            if c in (0x04, 0x24, 0x44):
                mat = d[o + 1]
            elif c == 0x05:
                draws.append((mat, d[o + 1], node))
            elif c in (0x06, 0x26, 0x46, 0x66):
                node = d[o + 1]
            elif c == 0x03:
                node = d[o + 1]
            elif c == 0x09:  # node mix: dest, count, then count * (matrix, mtx id, weight)
                o += 3 + d[o + 2] * 3
                continue
            n = size.get(c)
            if n is None:
                break
            o += n
        return draws

    def triangles(self, shape: int, color=(1.0, 1.0, 1.0), lit: bool = False):
        """(positions (n,3,3), texcoords (n,3,2) in texels, colours (n,3,3) 0-1) of one shape.
        lit: the material has a light on, so NORMAL sets the vertex colour to `color`."""
        key = (shape, tuple(color), lit)
        cache = self.__dict__.setdefault("_tri_cache", {})
        if key not in cache:
            cache[key] = self._triangles(shape, color, lit)
        return cache[key]

    def _triangles(self, shape: int, color, lit: bool = False):
        name, p = self.shapes[shape]
        d = self.d
        dl, dl_size = p + _u32(d, p + 8), _u32(d, p + 12)
        pos, uv, col = [], [], []
        tris_p, tris_t, tris_c = [], [], []
        v = [0, 0, 0]
        cur_uv, cur_c = (0.0, 0.0), tuple(color)
        prim = 0

        def emit():
            pos.append(tuple(v))
            uv.append(cur_uv)
            col.append(cur_c)

        def flush():
            n = len(pos)
            idx = []
            if prim == 0:
                idx = [(i, i + 1, i + 2) for i in range(0, n - 2, 3)]
            elif prim == 1:
                for i in range(0, n - 3, 4):
                    idx += [(i, i + 1, i + 2), (i, i + 2, i + 3)]
            elif prim == 2:
                idx = [((i, i + 1, i + 2) if i % 2 == 0 else (i + 1, i, i + 2)) for i in range(n - 2)]
            elif prim == 3:
                for i in range(0, n - 3, 2):
                    idx += [(i, i + 1, i + 3), (i, i + 3, i + 2)]
            for a, b, c in idx:
                tris_p.append((pos[a], pos[b], pos[c]))
                tris_t.append((uv[a], uv[b], uv[c]))
                tris_c.append((col[a], col[b], col[c]))
            pos.clear(), uv.clear(), col.clear()

        o, end = dl, dl + dl_size
        while o + 4 <= end:
            cmds = d[o:o + 4]
            o += 4
            for c in cmds:
                n = GX_PARAMS.get(c)
                if n is None:
                    o = end
                    break
                w = struct.unpack_from(f"<{n}I", d, o) if n else ()
                o += n * 4
                if c == 0x40:
                    flush()
                    prim = w[0] & 3
                elif c == 0x41:
                    flush()
                elif c == 0x20:
                    x = w[0]
                    cur_c = ((x & 31) / 31, ((x >> 5) & 31) / 31, ((x >> 10) & 31) / 31)
                elif c == 0x21 and lit:
                    cur_c = tuple(color)
                elif c == 0x22:
                    cur_uv = (_s(w[0] & 0xFFFF, 16) / 16, _s(w[0] >> 16, 16) / 16)
                elif c == 0x23:
                    v = [_s(w[0] & 0xFFFF, 16), _s(w[0] >> 16, 16), _s(w[1] & 0xFFFF, 16)]
                    emit()
                elif c == 0x24:
                    v = [_s(w[0] & 0x3FF, 10) << 6, _s((w[0] >> 10) & 0x3FF, 10) << 6, _s((w[0] >> 20) & 0x3FF, 10) << 6]
                    emit()
                elif c == 0x25:
                    v = [_s(w[0] & 0xFFFF, 16), _s(w[0] >> 16, 16), v[2]]
                    emit()
                elif c == 0x26:
                    v = [_s(w[0] & 0xFFFF, 16), v[1], _s(w[0] >> 16, 16)]
                    emit()
                elif c == 0x27:
                    v = [v[0], _s(w[0] & 0xFFFF, 16), _s(w[0] >> 16, 16)]
                    emit()
                elif c == 0x28:
                    v = [v[0] + _s(w[0] & 0x3FF, 10), v[1] + _s((w[0] >> 10) & 0x3FF, 10), v[2] + _s((w[0] >> 20) & 0x3FF, 10)]
                    emit()
        flush()
        p3 = np.array(tris_p, dtype=float).reshape(-1, 3, 3) / 4096 * self.pos_scale
        return p3, np.array(tris_t, dtype=float).reshape(-1, 3, 2), np.array(tris_c, dtype=float).reshape(-1, 3, 3)


def load_models(d: bytes) -> tuple[list[Model], TexSet | None]:
    b = blocks(d)
    models = []
    if "MDL0" in b:
        o = b["MDL0"]
        for _name, v in nitro_dict(d, o + 8):
            models.append(Model(d, o, o + _u32(v, 0)))
    tex = TexSet(d, b["TEX0"]) if "TEX0" in b else None
    return models, tex

"""Red, Blue and Yellow's pictures: Pokémon and trainer pictures, menu icons and overworld
sprites, in the map's colours."""
from __future__ import annotations

import numpy as np

from common.gameboy import decode_tiles
from common.images import outside
from gb1.pics import in_box, uncompress


# How sprites are coloured: rOBP0 = %11010000, colour 1 white, 2 light, 3 black (0 is clear)
OBP0 = [0, 0, 1, 3]
# Internal species numbers that decide which bank a Pokémon's picture is in (UncompressMonSprite)
MEW, FOSSIL_KABUTOPS, TANGELA, MOLTRES, BEEDRILL, STARMIE = 0x15, 0xB6, 0x1E, 0x49, 0x72, 0x98


class Sprites:
    """Pictures: Pokémon and trainer pictures, menu icons, overworld sprites and walking sheets, in their colours."""

    def colours(self, pal: int) -> np.ndarray:
        """Palette pal's four colours (Game Boy Color ones in Yellow, Super Game Boy ones else)."""
        from gb1.maps import _rgb
        table = "CGBBasePalettes" if "CGBBasePalettes" in self.rom.layout else "SuperPalettes"
        o = self.rom.at(table) + 8 * pal
        return np.array([_rgb(self.rom.u16(o + 2 * k)) for k in range(4)], dtype=np.uint8)

    def _pic(self, o: int, pal: int) -> np.ndarray:
        px = in_box(uncompress(self.rom.data, o)[0])
        rgba = np.zeros((56, 56, 4), dtype=np.uint8)
        rgba[:, :, :3] = self.colours(pal)[px]
        rgba[:, :, 3] = 255
        rgba[outside(px == 0), 3] = 0  # white is the background only where it reaches the edge
        return rgba

    def mon_pic(self, species: int) -> np.ndarray | None:
        """A Pokémon's front picture, 56×56, in its colours (MonsterPalettes)."""
        rom, d = self.rom, self.rom.data
        internal = self.internal_of.get(species)
        if internal is None:
            return None
        if species == 151 and "MewBaseStats" in rom.layout:
            base = rom.at("MewBaseStats")
        else:
            base = rom.at("BaseStats") + 28 * (species - 1)
        if d[base] != species:
            return None
        bank = (1 if internal == MEW and "MewBaseStats" in rom.layout else 0x0B if internal == FOSSIL_KABUTOPS
                else 0x09 if internal <= TANGELA else 0x0A if internal <= MOLTRES else 0x0B if internal <= BEEDRILL + 1
                else 0x0C if internal <= STARMIE else 0x0D)
        return self._pic(rom.ptr(bank, base + 11), d[rom.at("MonsterPalettes") + species])

    def pic_rgba(self, cls: int) -> np.ndarray | None:
        """A trainer class's picture, 56×56, in the colours trainers get in battle (MonsterPalettes' first)."""
        rom = self.rom
        if not 1 <= cls <= len(self.class_names):
            return None
        o = rom.ptr(rom.layout["TrainerPics"][0], rom.at("TrainerPicAndMoneyPointers") + 5 * (cls - 1))
        return self._pic(o, rom.data[rom.at("MonsterPalettes")])

    def icon_rgba(self, species: int, frames: int = 1) -> np.ndarray | None:
        """The front picture, cut to the Pokémon and fitted in 32×32 (16×16 for one frame); two
        frames are the GBA sheet layout, 32×64, the second a step up like a menu icon's hop."""
        from PIL import Image
        pic = self.mon_pic(species)
        if pic is None:
            return None
        ys, xs = np.nonzero(pic[:, :, 3])
        crop = pic[ys.min():ys.max() + 1, xs.min():xs.max() + 1]
        size = 32 if frames == 2 else 16
        h, w = crop.shape[:2]
        k = (size - 2) / max(h, w)
        img = Image.fromarray(crop, "RGBA").resize((max(1, round(w * k)), max(1, round(h * k))), Image.LANCZOS)
        a = np.array(img)
        a[:, :, 3] = np.where(a[:, :, 3] >= 128, 255, 0)
        out = np.zeros((size, size, 4), dtype=np.uint8)
        y0, x0 = size - 1 - a.shape[0], (size - a.shape[1]) // 2
        out[y0:y0 + a.shape[0], x0:x0 + a.shape[1]] = a
        if frames == 1:
            return out
        hop = np.zeros_like(out)
        hop[:-1] = out[1:]
        return np.vstack([out, hop])

    def _sprite_entry(self, sprite: int) -> tuple[int, int, int] | None:
        """(bank, address, size in bytes) of an overworld sprite (SpriteSheetPointerTable)."""
        rom, d = self.rom, self.rom.data
        o = rom.at("SpriteSheetPointerTable") + 4 * (sprite - 1)
        if not 1 <= sprite or d[o + 2] not in (0x40, 0xC0) or not 1 <= d[o + 3] < len(d) // 0x4000:
            return None
        return d[o + 3], rom.u16(o), d[o + 2]

    def sprite_frames(self, sprite: int) -> list[np.ndarray] | None:
        """Standing down, up, left; then walking down, up, left where the sprite has them."""
        e = self._sprite_entry(sprite)
        if e is None:
            return None
        bank, addr, size = e
        o = self.rom.offset(bank, addr)
        walking = size == 0xC0 and (bank, addr + 0xC0) not in self._sprite_starts
        tiles = decode_tiles(self.rom.data[o:o + size * (2 if walking else 1)])
        frames = []
        for f in range(len(tiles) // 4):
            img = np.zeros((16, 16), dtype=np.uint8)
            for i in range(4):
                img[(i // 2) * 8:(i // 2) * 8 + 8, (i % 2) * 8:(i % 2) * 8 + 8] = tiles[f * 4 + i]
            frames.append(img)
        return frames

    def _sprite_palette(self, gfx: int) -> np.ndarray:
        cols = self.colours(gfx >> 8)
        out = np.zeros((4, 4), dtype=np.uint8)
        for c in range(1, 4):
            out[c, :3], out[c, 3] = cols[OBP0[c]], 255
        return out

    def sprite_rgba(self, gfx: int, facing: str = "down") -> np.ndarray | None:
        frames = self.sprite_frames(gfx & 0xFF)
        if not frames:
            return None
        img = frames[min({"down": 0, "up": 1, "left": 2, "right": 2}.get(facing, 0), len(frames) - 1)]
        if facing == "right" and len(frames) > 1:
            img = img[:, ::-1]
        return self._sprite_palette(gfx)[img]

    def sprite_sheet(self, gfx: int) -> np.ndarray | None:
        """Walking sheet like the GBA one: rows down, up, left, right; columns standing, step, step."""
        frames = self.sprite_frames(gfx & 0xFF)
        if not frames:
            return None
        f = lambda i: frames[i] if i < len(frames) else frames[min(i - 3, len(frames) - 1)] if i >= 3 else frames[min(i, len(frames) - 1)]
        rows = [[f(0), f(3), f(3)[:, ::-1]], [f(1), f(4), f(4)[:, ::-1]], [f(2), f(5), f(2)]]
        rows.append([x[:, ::-1] for x in rows[2]])
        return self._sprite_palette(gfx)[np.vstack([np.hstack(r) for r in rows])]

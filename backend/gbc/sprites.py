"""Gold, Silver and Crystal's pictures: overworld sprites (people, the big Snorlax, Pokémon standing
in the world), menu icons and trainer pictures, in their colours."""
from __future__ import annotations

import numpy as np

from common.gameboy import decode_tiles
from common.images import outside


SHINY_SPRITE = 0x100  # a sprite number + this: the same Pokémon in its shiny colours (the Red Gyarados)
# Big 32×32 sprites (pokegold's data/sprites/facings.asm): (y, x, flip, tile) for each 8×8 piece.
# Snorlax and the Lapras doll are a left half and its mirror; the Onix doll has its own layout.
_SYM = [(y, x, False, (y // 8) * 2 + x // 8) for y in (0, 8, 16, 24) for x in (0, 8)]
BIG_SYMMETRIC = _SYM + [(y, 24 - x, True, t) for y, x, _f, t in _SYM]
BIG_ASYMMETRIC = [(0, 0, False, 0), (0, 8, False, 1), (8, 0, False, 4), (8, 8, False, 5), (16, 8, False, 7),
                  (24, 8, False, 0xA), (0, 24, False, 3), (0, 16, False, 2), (8, 24, True, 2), (8, 16, False, 6),
                  (16, 24, False, 9), (16, 16, False, 8), (24, 24, True, 4), (24, 16, False, 0xB)]
BIG_SPRITES = {0x33: BIG_SYMMETRIC, 0x47: BIG_SYMMETRIC, 0x50: BIG_ASYMMETRIC}  # Snorlax, Lapras doll, Onix doll
WALKING_SPRITE, STANDING_SPRITE, STILL_SPRITE = 1, 2, 3



class Sprites:
    """Pictures: overworld sprites and walking sheets, Pokémon menu icons, trainer pictures, and their palettes."""

    def icon_rgba(self, species: int, frames: int = 1) -> np.ndarray | None:
        """The menu icon in the Pokémon's own two colours. One frame: 16×16. Two frames: the GBA
        games' sheet layout, 32×64, each frame doubled to fill its 32×32 square like theirs."""
        rom = self.rom
        if not 1 <= species <= 251:
            return None
        icon = rom.data[rom.at("MonMenuIcons") + species - 1]
        o = rom.offset(rom.layout["Icons"][0], rom.u16(rom.at("IconPointers") + 2 * icon))
        tiles = decode_tiles(rom.data[o:o + 8 * 16])
        img = np.zeros((32, 16), dtype=np.uint8)
        for i in range(8):
            img[(i // 2) * 8:(i // 2) * 8 + 8, (i % 2) * 8:(i % 2) * 8 + 8] = tiles[i]
        pal = self.mon_palette(species)[img]
        if frames == 1:
            return pal[:16]
        return pal.repeat(2, axis=0).repeat(2, axis=1)

    def mon_palette(self, species: int, shiny: bool = False) -> np.ndarray:
        """Clear, the Pokémon's light and dark colour (as on its picture), and black."""
        rom = self.rom
        p = rom.at("PokemonPalettes") + species * 8 + (4 if shiny else 0)
        out = [(0, 0, 0, 0)]
        for v in (rom.u16(p), rom.u16(p + 2)):
            r, g, b = v & 31, (v >> 5) & 31, (v >> 10) & 31
            out.append(((r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2), 255))
        return np.array(out + [(16, 16, 24, 255)], dtype=np.uint8)

    def pic_rgba(self, group: int) -> np.ndarray | None:
        """A trainer class's picture, 56×56, in its colours."""
        rom, d = self.rom, self.rom.data
        if not 1 <= group <= len(self.class_names):
            return None
        e = rom.at("TrainerPicPointers") + 3 * (group - 1)
        bank = rom.pic_bank(d[e])
        tiles = decode_tiles(rom.lz(rom.offset(bank, rom.u16(e + 1)))[:49 * 16])
        img = np.zeros((56, 56), dtype=np.uint8)
        for i in range(min(49, len(tiles))):  # tiles go down the columns
            img[(i % 7) * 8:(i % 7) * 8 + 8, (i // 7) * 8:(i // 7) * 8 + 8] = tiles[i]
        p = rom.at("TrainerPalettes") + 4 * group  # the player's comes first
        out = [(248, 248, 248, 255)]
        for v in (rom.u16(p), rom.u16(p + 2)):
            r, g, b = v & 31, (v >> 5) & 31, (v >> 10) & 31
            out.append(((r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2), 255))
        rgba = np.array(out + [(16, 16, 24, 255)], dtype=np.uint8)[img]
        rgba[outside(img == 0), 3] = 0  # white is the background only where it reaches the edge
        return rgba

    def sprite_sheet(self, sprite: int) -> np.ndarray | None:
        """Walking sheet like the GBA one: rows down, up, left, right; columns standing, step, step."""
        frames = self.sprite_frames(sprite)
        if not frames:
            return None
        pal = self._ob_palette(self._sprite_pal.get(sprite, 0))
        f = lambda i: frames[min(i, len(frames) - 1)]
        rows = [[f(0), f(3), f(3)[:, ::-1]], [f(1), f(4), f(4)[:, ::-1]], [f(2), f(5), f(2)]]
        rows.append([x[:, ::-1] for x in rows[2]])
        return pal[np.vstack([np.hstack(r) for r in rows])]

    def sprite_frames(self, sprite: int) -> list[np.ndarray] | None:
        rom = self.rom
        self._sprite_pal = getattr(self, "_sprite_pal", {})
        shiny, sprite = sprite >= SHINY_SPRITE, sprite % SHINY_SPRITE
        if 0x80 <= sprite < 0xE0:  # a Pokémon, drawn with its menu icon
            species = rom.data[rom.at("SpriteMons") + sprite - 0x80]
            if not 1 <= species <= 251:
                return None
            icon = rom.data[rom.at("MonMenuIcons") + species - 1]
            o = rom.offset(rom.layout["Icons"][0], rom.u16(rom.at("IconPointers") + 2 * icon))
            tiles = decode_tiles(rom.data[o:o + 8 * 16])
            frames = []
            for f in range(2):
                img = np.zeros((16, 16), dtype=np.uint8)
                for i in range(4):
                    img[(i // 2) * 8:(i // 2) * 8 + 8, (i % 2) * 8:(i % 2) * 8 + 8] = tiles[f * 4 + i]
                frames.append(img)
            self._sprite_pal[sprite + (SHINY_SPRITE if shiny else 0)] = -(species + (SHINY_SPRITE if shiny else 0))
            return [frames[0], frames[0], frames[0], frames[1], frames[1], frames[1]]
        if not 1 <= sprite <= rom.layout["OverworldSpriteCount"]:
            return None  # the Day Care's two and the ones the story swaps in
        o = rom.at("OverworldSprites") + 6 * (sprite - 1)
        ptr, length, bank, pal = rom.u16(o), rom.data[o + 2], rom.data[o + 3], rom.data[o + 5]  # o + 4: its kind
        gfx = rom.data[rom.offset(bank, ptr):rom.offset(bank, ptr) + length * 16]
        tiles = decode_tiles(gfx)
        self._sprite_pal[sprite] = pal
        if sprite in BIG_SPRITES:  # one 32×32 picture, whichever way it faces
            img = np.zeros((32, 32), dtype=np.uint8)
            for y, x, flip, t in BIG_SPRITES[sprite]:
                if t < len(tiles):
                    img[y:y + 8, x:x + 8] = tiles[t][:, ::-1] if flip else tiles[t]
            return [img] * 6
        frames = []
        for f in range(len(tiles) // 4):
            img = np.zeros((16, 16), dtype=np.uint8)
            for i in range(4):
                img[(i // 2) * 8:(i // 2) * 8 + 8, (i % 2) * 8:(i % 2) * 8 + 8] = tiles[f * 4 + i]
            frames.append(img)
        self._sprite_pal[sprite] = pal
        return frames

    def sprite_rgba(self, sprite: int, facing: str = "down") -> np.ndarray | None:
        frames = self.sprite_frames(sprite)
        if not frames:
            return None
        pick = {"down": 0, "up": 1, "left": 2, "right": 2}.get(facing, 0)
        img = frames[min(pick, len(frames) - 1)]
        if facing == "right" and len(frames) > 2:
            img = img[:, ::-1]
        pal = self._ob_palette(self._sprite_pal.get(sprite, 0))
        return pal[img]

    def _ob_palette(self, p: int) -> np.ndarray:
        rom = self.rom
        if p < 0:  # a Pokémon standing in the world, drawn with its icon: -species (+ SHINY_SPRITE)
            return self.mon_palette(-p % SHINY_SPRITE, -p >= SHINY_SPRITE)
        base = rom.at("MapObjectPals") + 8 * 8 * 1  # daytime set
        out = np.zeros((4, 4), dtype=np.uint8)
        for c in range(4):
            v = rom.u16(base + (p & 7) * 8 + c * 2)
            r, g, b = v & 31, (v >> 5) & 31, (v >> 10) & 31
            out[c] = ((r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2), 0 if c == 0 else 255)
        return out

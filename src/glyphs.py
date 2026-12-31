"""Літери для шрифтів годинника.

Стокові шрифти зроблено з Inter, тож літери, яких їм бракує, беруться з того самого Inter і тим самим
растеризатором FreeType (легкий автохінтинг).
"""

import subprocess

import freetype
from wp2apps import bitfont

# остання літера назви файла шрифту (font28m.font) -> накреслення Inter
STYLES = {"m": "Medium", "r": "Regular", "l": "Light"}

LOAD_FLAGS = freetype.FT_LOAD_RENDER | freetype.FT_LOAD_TARGET_LIGHT


def inter(style: str) -> freetype.Face:
    """Накреслення Inter, встановлене в системі."""
    path = subprocess.run(
        ["fc-match", "-f", "%{file}", f"Inter:style={style}"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    if f"Inter-{style}" not in path:
        raise SystemExit(f"Немає шрифту Inter {style}: встановіть fonts-inter (знайшлося {path})")
    return freetype.Face(path)


def render(face: freetype.Face, size: int, code: int, bpp: int) -> bitfont.Glyph:
    """Символ `code` заввишки `size` пікселів, `bpp` бітів прозорості на піксель."""
    face.set_pixel_sizes(0, size)
    glyph = draw(face, code, bpp)
    return glyph._replace(adv=int(face.glyph.linearHoriAdvance / 65536))


def draw(face: freetype.Face, code: int, bpp: int) -> bitfont.Glyph:
    """Символ `code` у розмірі, який уже задано для `face`."""
    face.load_char(chr(code), LOAD_FLAGS)
    slot, bitmap = face.glyph, face.glyph.bitmap
    if not bitmap.rows:
        raise ValueError(f"порожній символ U+{code:04X}")
    levels = (1 << bpp) - 1
    rows = [
        [(bitmap.buffer[y * bitmap.pitch + x] * levels + 127) // 255 for x in range(bitmap.width)]
        for y in range(bitmap.rows)
    ]
    advance = round(slot.linearHoriAdvance / 65536)
    return bitfont.glyph(advance, slot.bitmap_left, slot.bitmap_top - bitmap.rows, rows, bpp)

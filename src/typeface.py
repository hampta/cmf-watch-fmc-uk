"""Моноширинні шрифти замість Inter: Iosevka для тексту, JetBrains Mono для великих цифр.

Точковий шрифт Nothing (`font36n`, `nm*`) і символи, яких у нових шрифтах немає, лишаються стоковими.
"""

import re
import struct
from pathlib import Path

import freetype
from wp2apps import bitfont

import glyphs

# font28m.font: розмір 28, накреслення m
TEXT_FONT = re.compile(r"(?:font|fnt|num)(\d+)(el|e|l|r|m)\.font")
WEIGHTS = {"el": 200, "e": 200, "l": 300, "r": 400, "m": 500}
IOSEVKA = {200: "Light", 300: "Light", 400: "Regular", 500: "Medium"}

ADDED = set(map(ord, "ʼ₴"))  # чого бракує стоковому шрифту сповіщень

LARGE = 44  # від цього розміру цифри великі
FIGURES = set(map(ord, "0123456789:.,'\"-+/%"))
LETTERS = {
    *range(0x21, 0x250),  # латиниця
    0x2BC,  # апостроф
    *range(0x400, 0x530),  # кирилиця
    *range(0x2010, 0x203B),  # тире, лапки, три крапки
    *map(ord, "€₴№™"),
} - {0xA0, 0xAD, *range(0x2028, 0x2030)}  # пробіли та невидимі знаки
CAP_HEIGHT = 0.728  # висота великих літер Inter відносно розміру


class Typeface:
    """Шрифт, чиї великі літери такі самі заввишки, як в Inter того самого розміру."""

    def __init__(self, path: Path, weight: int | None = None):
        self.face = freetype.Face(str(path))
        if weight is not None:
            self.face.set_var_design_coords([weight])
        self.face.set_char_size(1000 * 64)
        self.face.load_char("Н", freetype.FT_LOAD_NO_HINTING)
        self.scale = CAP_HEIGHT * 1000 * 64 / self.face.glyph.metrics.horiBearingY

    def has(self, code: int) -> bool:
        return bool(self.face.get_char_index(code))

    def render(self, size: int, code: int, bpp: int) -> bitfont.Glyph:
        self.face.set_char_size(round(size * self.scale * 64))
        return glyphs.draw(self.face, code, bpp)


def replace(files: dict[str, bytes], folder: Path) -> dict[str, bytes]:
    """Ті самі файли з новими літерами в шрифтах. `folder`: де лежать Iosevka й JetBrains Mono."""
    result = dict(files)
    for name, data in files.items():
        # sans32: сповіщення й довгі тексти, літери такі самі, як у font32m
        if match := TEXT_FONT.fullmatch("font32m.font" if name == "sans32.font" else name):
            weight = WEIGHTS[match[2]]
            text = Typeface(folder / f"IosevkaCharonMono-{IOSEVKA[weight]}.ttf")
            figures = Typeface(folder / "JetBrainsMono.ttf", weight)
            font = bitfont.parse(data)
            new = restyle(font, int(match[1]), text, figures)
            if name == "sans32.font":
                new |= {code: text.render(int(match[1]), code, font.bpp) for code in ADDED}
            result[name] = write(font, new)
    return result


def restyle(font: bitfont.Font, size: int, text: Typeface, figures: Typeface) -> dict[int, bitfont.Glyph]:
    """Нові символи для шрифту `font`."""
    unpacked = font.head[0x29] == 0  # шрифти num*: лише цифри, без стиснення
    new = {}
    for code, old in font.glyphs.items():
        face = figures if size >= LARGE and code in FIGURES else text
        if code not in LETTERS or not face.has(code):
            if unpacked and code != 0x20:
                raise ValueError(f"у шрифті немає U+{code:04X}, а стоковий символ не стиснений")
            continue
        glyph = face.render(size, code, font.bpp)
        if code in FIGURES:
            glyph = no_wider(glyph, old.adv)
        new[code] = glyph
    loosen(font, new, size, figures if size >= LARGE else text)
    space = bitfont.Glyph(text.render(size, ord("n"), font.bpp).adv, 0, 0, 0, 0, b"")
    return new | {code: space for code in (0x20, 0xA0) if code == 0x20 or code in font.glyphs}


def write(font: bitfont.Font, new: dict[int, bitfont.Glyph]) -> bytes:
    head = bytearray(font.head)
    if head[0x29] == 0:  # num* стає стисненим, а рядок завжди заввишки з цифри
        head[0x29] = 1
        digits = [new[code] for code in range(ord("0"), ord("9") + 1)]
        up, down = struct.unpack_from("<hh", head, 0x10)
        up, down = max(up, *(g.y + g.h for g in digits)), min(down, *(g.y for g in digits))
        struct.pack_into("<hh", head, 0x10, up, down)
    return bitfont.write(bitfont.Font(bytes(head), font.glyphs | new))


def no_wider(glyph: bitfont.Glyph, limit: int) -> bitfont.Glyph:
    """Символ не ширший за стоковий.

    Написи з цифр мають сталу ширину, і зайвий піксель переносить їх на новий рядок.
    """
    if glyph.adv <= limit:
        return glyph
    return glyph._replace(adv=limit, x=(limit - glyph.w) // 2)


def loosen(font: bitfont.Font, new: dict[int, bitfont.Glyph], size: int, face: Typeface) -> None:
    """Дає знакам між цифрами стільки місця, скільки звільнили дві вужчі цифри поруч: час не стає ширшим."""
    spare = 2 * min(font.glyphs[code].adv - new[code].adv for code in range(ord("0"), ord("9") + 1))
    for code in map(ord, ":.,"):
        if code in new:
            new[code] = no_wider(face.render(size, code, font.bpp), font.glyphs[code].adv + spare)

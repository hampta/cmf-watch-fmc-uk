"""Інші шрифти замість Inter: один для тексту, другий для великих цифр.

Точковий шрифт Nothing (`font36n`, `nm*`) і символи, яких у нових шрифтах немає, лишаються стоковими.
"""

import re
import struct
from pathlib import Path
from typing import NamedTuple

import freetype
from wp2apps import bitfont

import glyphs

# font28m.font: розмір 28, накреслення m
TEXT_FONT = re.compile(r"(?:font|fnt|num)(\d+)(el|e|l|r|m)\.font")
WEIGHTS = {"el": 200, "e": 200, "l": 300, "r": 400, "m": 500}
IOSEVKA = {300: "Light", 400: "Regular", 500: "Medium"}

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
SAMPLE = "Сповіщення Налаштування Яскравість"
SAMPLE_WIDTH = 19.17  # скільки займає цей текст в Inter Medium розміру 1


class Family:
    """Шрифт із файла на кожне накреслення або з одного змінного файла."""

    def __init__(self, files: dict[int, bytes]):
        """`files`: насиченість (400 звичайна) -> файл."""
        self.faces = {weight: glyphs.open_face(data) for weight, data in files.items()}

    def face(self, weight: int) -> freetype.Face:
        nearest = min(self.faces, key=lambda found: (abs(found - weight), found))
        face = self.faces[nearest]
        glyphs.set_weight(face, weight)
        return face

    def check(self) -> None:
        """Зупиняє збірку зі шрифтом, у якому немає цифр чи української."""
        face = self.face(400)
        missing = [letter for letter in NEEDED if not face.get_char_index(letter)]
        if missing:
            raise ValueError(f"у шрифті немає символів: {' '.join(missing)}")


NEEDED = "0123456789:.,-/%+АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯабвгґдеєжзиіїйклмнопрстуфхцчшщьюя"


class Fonts(NamedTuple):
    text: Family | None  # None: Inter
    figures: Family | None  # від LARGE


def mono(folder: Path) -> Fonts:
    """Iosevka й JetBrains Mono з теки, куди їх кладе build.sh."""
    text = {w: (folder / f"IosevkaCharonMono-{name}.ttf").read_bytes() for w, name in IOSEVKA.items()}
    return Fonts(Family(text), Family({400: (folder / "JetBrainsMono.ttf").read_bytes()}))


class Typeface:
    """Накреслення з великими літерами заввишки, як в Inter того самого розміру. `fit`: і текст не ширший."""

    def __init__(self, family: Family, weight: int, fit: bool):
        self.family, self.weight = family, weight
        face = self.face()
        face.set_char_size(1000 * 64)
        face.load_char("Н", freetype.FT_LOAD_NO_HINTING)
        self.scale = CAP_HEIGHT * 1000 * 64 / face.glyph.metrics.horiBearingY
        width = 0.0
        for letter in SAMPLE:
            face.load_char(letter, freetype.FT_LOAD_NO_HINTING)
            width += face.glyph.linearHoriAdvance / 65536 / 1000
        if fit:
            self.scale *= min(1, SAMPLE_WIDTH * 1.02 / (width * self.scale))

    def face(self) -> freetype.Face:
        return self.family.face(self.weight)

    def has(self, code: int) -> bool:
        return bool(self.face().get_char_index(chr(code)))

    def render(self, size: int, code: int, bpp: int) -> bitfont.Glyph:
        face = self.face()
        face.set_char_size(round(size * self.scale * 64))
        return glyphs.draw(face, code, bpp)

    def space(self, size: int) -> bitfont.Glyph:
        face = self.face()
        face.set_char_size(round(size * self.scale * 64))
        return glyphs.space(face)


def replace(files: dict[str, bytes], fonts: Fonts) -> dict[str, bytes]:
    """Ті самі файли з новими літерами в шрифтах."""
    for family in filter(None, fonts):
        family.check()
    result = dict(files)
    for name, data in files.items():
        # sans32: сповіщення й довгі тексти, літери такі самі, як у font32m
        if match := TEXT_FONT.fullmatch("font32m.font" if name == "sans32.font" else name):
            size, weight = int(match[1]), WEIGHTS[match[2]]
            text = fonts.text and Typeface(fonts.text, weight, fit=True)
            figures = fonts.figures and Typeface(fonts.figures, weight, fit=False)
            font = bitfont.parse(data)
            if font.head[0x29] == 0 and not (figures if size >= LARGE else text):
                continue  # num*: або всі цифри нові, або жодної
            new = restyle(font, size, text, figures)
            if name == "sans32.font" and text:
                new |= {code: text.render(size, code, font.bpp) for code in ADDED if text.has(code)}
            result[name] = write(font, new) if new else data
    return result


def restyle(
    font: bitfont.Font, size: int, text: Typeface | None, figures: Typeface | None
) -> dict[int, bitfont.Glyph]:
    """Нові символи для шрифту `font`."""
    unpacked = font.head[0x29] == 0  # шрифти num*: лише цифри, без стиснення
    new = {}
    for code, old in font.glyphs.items():
        face = figures if size >= LARGE and code in FIGURES else text
        if face is None or code not in LETTERS or not face.has(code):
            if unpacked and face and code != 0x20:
                raise ValueError(f"у шрифті немає U+{code:04X}, а стоковий символ не стиснений")
            continue
        glyph = face.render(size, code, font.bpp)
        if code in FIGURES:
            glyph = no_wider(glyph, old.adv)
        new[code] = glyph
    if digits := figures if size >= LARGE else text:
        loosen(font, new, size, digits)
    if not text:
        return new
    space = text.space(size)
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

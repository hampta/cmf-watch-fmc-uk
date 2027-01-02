"""Вхід для worker.js. Стоковий образ лежить у файлі, поки відкрита сторінка."""

import json
from functools import cache
from pathlib import Path

from wp2apps import bitfont, firmware

import image
import program
import resources
import strings
import typeface
from container import Container

ROOT = Path("/fw")
STOCK = ROOT / "stock.bin"
WIDTH_FONT = "font28m.font"  # ширину написів порівнюємо в одному шрифті, на екранах вони різні


def family(files) -> typeface.Family | None:
    return typeface.Family({int(weight): bytes(data) for weight, data in files}) if files else None


def font_pair(text, figures) -> typeface.Fonts | None:
    text, figures = family(text), family(figures)
    return typeface.Fonts(text, figures) if text or figures else None


def numbered(changes: str) -> dict[int, str]:
    return {int(number): text for number, text in json.loads(changes).items()}


def build(
    chosen: str, text, figures, changes: str, replies: str, accent: str, sound: str, channels: str, city: str, say
) -> bytes:
    kit = ROOT / "kit"
    tools = image.Kit(
        program.Stub.read(kit), (kit / "emoji.rom").read_bytes(), (kit / "loader.wp2app").read_bytes()
    )
    fonts = font_pair(text, figures)
    return image.build(
        STOCK.read_bytes(),
        tools,
        frozenset(json.loads(chosen)),
        fonts,
        say,
        numbered(changes),
        json.loads(replies),
        accent or None,
        sound or None,
        channels or None,
        city or None,
    )


# --- тексти -------------------------------------------------------------------


@cache
def stock_files() -> dict[str, bytes]:
    return firmware.sdfs_files(Container(STOCK.read_bytes()).unpacked("res.bin"))


@cache
def originals() -> list[str]:
    _, entries = strings.parse(stock_files()["bt_watch.eng"])
    return [entry.text.rstrip(b"\0").decode() for entry in entries]


def texts() -> str:
    """Номер, англійський текст і наш переклад."""
    english = originals()
    return json.dumps(
        [[number, english[number - 1], text] for number, text in resources.read_texts().items()]
    )


# --- справжні літери ----------------------------------------------------------


def width(font: bitfont.Font, text: str) -> int:
    unknown = font.glyphs[ord("0")].adv
    return max(
        sum(font.glyphs[ord(c)].adv if ord(c) in font.glyphs else unknown for c in line)
        for line in text.split("\n")
    )


def with_letters(name: str, letters: str, fonts: typeface.Fonts | None) -> bitfont.Font:
    files = {name: stock_files()[name]}
    resources.add_letters(files, set(resources.ALPHABET) | {c for c in letters if ord(c) >= 0xA0})
    if fonts:
        files = typeface.replace(files, fonts)
    return bitfont.parse(files[name])


@cache
def limits() -> dict[int, int]:
    """Скільки місця точно є: найширший напис серед стокових мов і нашого перекладу, обидва в Inter."""
    ours = resources.read_texts()
    font = with_letters(WIDTH_FONT, "".join(ours.values()), None)
    widest = {number: width(font, text) for number, text in ours.items()}
    for name, data in stock_files().items():
        if name.startswith("bt_watch.") and name not in ("bt_watch.sty", "bt_watch.res"):
            for number, entry in enumerate(strings.parse(data)[1], 1):
                if number in widest:
                    text = entry.text.rstrip(b"\0").decode(errors="replace")
                    widest[number] = max(widest[number], width(font, text))
    return widest


def preview(text, figures, changes: str, lines: str) -> dict:
    """Пікселі написів і номери текстів, яким може бракувати місця.

    `lines`: [файл шрифту, номер тексту або сам текст, ширина]. Довгі тексти переносяться по словах.
    """
    fonts = font_pair(text, figures)
    ours = resources.read_texts() | numbered(changes)
    everything = "".join(ours.values())
    made: dict[str, bitfont.Font] = {}

    def font(name: str) -> bitfont.Font:
        if name not in made:
            made[name] = with_letters(name, everything, fonts)
        return made[name]

    drawn = []
    for name, what, room in json.loads(lines):
        words = ours[what] if isinstance(what, int) else what
        drawn.append([draw(font(name), row) for row in wrap(font(name), words, room)])
    wide = [
        number
        for number, words in ours.items()
        if "\n" not in words and len(words) < 40 and width(font(WIDTH_FONT), words) > limits()[number] * 1.02
    ]
    return {"lines": drawn, "wide": wide}


def wrap(font: bitfont.Font, text: str, room: int) -> list[str]:
    if "\n" not in text and len(text) < 40:
        return [text]
    rows = []
    for paragraph in text.split("\n"):
        row = ""
        for word in paragraph.split(" "):
            longer = f"{row} {word}" if row else word
            if row and width(font, longer) > room:
                rows.append(row)
                longer = word
            row = longer
        rows.append(row)
    return rows


def plain(glyph: bitfont.Glyph, bpp: int) -> list[list[int]]:
    """Пікселі символу зі шрифтів num*: там вони не стиснені."""
    bits = int.from_bytes(glyph.data, "big")
    total = len(glyph.data) * 8
    levels = [bits >> (total - bpp * (i + 1)) & (1 << bpp) - 1 for i in range(glyph.w * glyph.h)]
    return [levels[i : i + glyph.w] for i in range(0, len(levels), glyph.w)]


def draw(font: bitfont.Font, text: str) -> dict:
    """Один рядок: прозорість пікселів 0..255 і де проходить основа рядка."""
    shown = [font.glyphs[ord(c)] for c in text if ord(c) in font.glyphs]
    up = max((g.y + g.h for g in shown), default=1)
    down = min(0, *(g.y for g in shown)) if shown else 0
    across, down_to, scale = sum(g.adv for g in shown) + 4, up - down, 255 // ((1 << font.bpp) - 1)
    pixels, x = bytearray(across * down_to), 0
    for glyph in shown:
        rows = (bitfont.unpack if font.head[0x29] else plain)(glyph, font.bpp) if glyph.w and glyph.h else []
        for i, row in enumerate(rows):
            start = (up - glyph.y - glyph.h + i) * across + x + glyph.x
            for k, level in enumerate(row):
                if level and 0 <= start + k < len(pixels):
                    pixels[start + k] = max(pixels[start + k], level * scale)
        x += glyph.adv
    return {"width": across, "height": down_to, "base": up, "pixels": bytes(pixels)}

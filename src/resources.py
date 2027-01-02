"""Розділи ресурсів: `res.bin` (`/NAND:A`) з українською мовою замість болгарської і `fonts.bin` (`/NAND:C`)
зі шрифтом сповіщень (і хвостом картинок емодзі, якщо частину `emoji` увімкнено).
"""

import re
import struct
from collections.abc import Sequence
from pathlib import Path

from wp2apps import bitfont, firmware

import dotfont
import glyphs
import parts
import strings
import typeface
import watchfaces

TEXTS = Path(__file__).resolve().parents[1] / "text" / "uk.txt"
QUOTES = set("‘’“”")  # у стокових шрифтах завширшки з ієрогліф: «зв’ язок»
ALPHABET = "АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯабвгґдеєжзиіїйклмнопрстуфхцчшщьюя"
CYCLE_DATE_STRINGS = (170, 172, 174)

# сповіщення пишуть люди, тож у їхніх шрифтах потрібна вся кирилиця, латиниця з діакритикою і звичайні знаки
MESSAGE_FONTS = ("font24m.font", "font28m.font", "font32m.font")
MESSAGE_LETTERS = {
    *map(chr, range(0xA1, 0x180)),
    *map(chr, range(0x400, 0x460)),
    *"ґҐ–—‘’“”„•…‰‹›€₴№™−",
} - {"\xad", "ŉ"}  # невидимий знак і літера, якої немає в Inter

PARTITION_SIZE = 10 << 20
LANGUAGE_NAME = 313  # номер рядка з назвою мови: "Български" у всіх файлах мов

# підстановки printf: вони мають збігатися з оригіналом, інакше програма прочитає не те, що їй дали
FORMAT = re.compile(r"%[-+0#]*\d*(?:\.\d+)?(?:hh|h|ll|l)?[a-zA-Z%]")


def build(
    stock: bytes,
    chosen: frozenset[str],
    loader: bytes,
    fonts: typeface.Fonts | None,
    changes: dict[int, str] | None = None,
    replies: Sequence[str] | None = None,
) -> bytes:
    """Повертає новий `res.bin`.

    `loader`: пакет App Loader, який прошивка сама ставить під час запуску. `fonts`: шрифти замість Inter.
    """
    files = firmware.sdfs_files(stock)
    if pack(files) != stock:
        raise ValueError("не вдалося відтворити стоковий res.bin байт у байт")
    texts = read_texts() | (changes or {}) if "ukrainian" in chosen else {}
    if texts:
        check(texts, files["bt_watch.eng"])
        files = add_language(files, texts)
    if "dates" in chosen:
        cycle_dates(files)
    extra_reply_chars = set("".join(replies)) if replies else set()
    # підписи екранів FMC українські за будь-якої мови
    add_letters(files, set("".join(texts.values())) | set(ALPHABET) | extra_reply_chars)
    messages = {name: files[name] for name in MESSAGE_FONTS}
    add_letters(messages, MESSAGE_LETTERS)
    files |= messages
    if "ukrainian" in chosen and "font36n.font" in files:
        files["font36n.font"] = dotfont.extend(files["font36n.font"])
    if fonts:
        files = typeface.replace(files, fonts)
    if "loader" in chosen:
        files["L.pkg"] = loader
    return pack(files)


def notification_font(
    stock: bytes,
    fonts: typeface.Fonts | None,
    emoji_ext: bytes | None = None,
    chosen: frozenset[str] = parts.ALL,
) -> bytes:
    """Розділ `fonts.bin` зі шрифтом сповіщень, українськими днями тижня на циферблатах і хвостом емодзі."""
    files = firmware.sdfs_files(stock)
    if pack(files) != stock:
        raise ValueError("не вдалося відтворити стоковий fonts.bin байт у байт")
    if fonts:
        files = typeface.replace(files, fonts)
    else:
        add_letters(files, set(ALPHABET) | QUOTES | set("ʼ₴"))
    if "weekdays" in chosen:
        watchfaces.localize(files, fonts)
    if emoji_ext is not None:
        files["emoji28.font"] = emoji_ext
    result = pack(files)
    if len(result) > len(stock):
        raise ValueError(f"fonts.bin завеликий: {len(result)}, а стоковий {len(stock)}")
    return result


def read_texts() -> dict[int, str]:
    """`text/uk.txt`: номер рядка в прошивці -> текст."""
    texts = {}
    for line in TEXTS.read_text(encoding="utf-8").splitlines():
        number, text = line.split("|", 1)
        if int(number) in texts:
            raise SystemExit(f"{TEXTS.name}: рядок {number} є двічі")
        texts[int(number)] = text.replace("\\n", "\n")
    return texts


def check(texts: dict[int, str], english: bytes) -> None:
    """Зупиняє збірку, якщо в перекладі загубилася чи змінилася підстановка (`%d`, `%s`)."""
    _, originals = strings.parse(english)
    for number, text in texts.items():
        if not 1 <= number <= len(originals):
            raise SystemExit(f"{TEXTS.name}: рядка {number} у прошивці немає")
        original = originals[number - 1].text.rstrip(b"\0").decode()
        wanted, got = FORMAT.findall(original), FORMAT.findall(text)
        if wanted != got:
            raise SystemExit(f"{TEXTS.name}, рядок {number}: треба {wanted}, а є {got}: {text!r}")


def add_language(files: dict[str, bytes], texts: dict[int, str]) -> dict[str, bytes]:
    """Українська замість болгарської, під іменем `bt_watch.uk` (чому саме так, див. docs/how-it-works.md)."""
    header, english = strings.parse(files["bt_watch.eng"])
    _, bulgarian = strings.parse(files["bt_watch.bg"])
    entries = []
    for number, (original, old) in enumerate(zip(english, bulgarian, strict=True), 1):
        if number in texts:
            text = texts[number].encode() + b"\0"
        else:
            # не перекладене лишається англійською, а порожнє (NULL) порожнім
            text = old.text if old.text == b"NULL\0" else original.text
        entries.append(original._replace(text=text))
    files = {"bt_watch.uk" if name == "bt_watch.bg" else name: data for name, data in files.items()}
    files["bt_watch.uk"] = strings.build(header, entries)

    # назва мови в меню є в кожному файлі мови
    name = texts[LANGUAGE_NAME].encode() + b"\0"
    for file in files:
        if file.startswith("bt_watch.") and file not in ("bt_watch.sty", "bt_watch.res", "bt_watch.uk"):
            header, entries = strings.parse(files[file])
            entry = entries[LANGUAGE_NAME - 1]
            if entry.text.decode() != "Български\0":
                raise ValueError(f"{file}: рядок {LANGUAGE_NAME} не назва мови: {entry.text!r}")
            entries[LANGUAGE_NAME - 1] = entry._replace(text=name)
            files[file] = strings.build(header, entries)
    return files


def cycle_dates(files: dict[str, bytes]) -> None:
    """Дати циклу 30.12.2026 в усіх мовах, бо числа переставляє спільний код (`day_before_month`)."""
    for name in files:
        if name.startswith("bt_watch.") and name not in ("bt_watch.sty", "bt_watch.res"):
            header, entries = strings.parse(files[name])
            for number in CYCLE_DATE_STRINGS:
                old = entries[number - 1].text
                new = re.sub(rb"%04u.*?%02u.*?%02u", b"%02u.%02u.%04u", old)
                if new == old:
                    raise ValueError(f"{name}: у рядку {number} немає дати")
                entries[number - 1] = entries[number - 1]._replace(text=new)
            files[name] = strings.build(header, entries)


def add_letters(files: dict[str, bytes], letters: set[str]) -> None:
    """Дописує `letters` у кожен шрифт, що вже має кирилицю. Зі стокових символів змінюються лише лапки."""
    for name, data in files.items():
        # sans32: сповіщення й довгі тексти, літери такі самі, як у font32m
        match = re.fullmatch(r"font(\d+)([a-z])\.font", "font32m.font" if name == "sans32.font" else name)
        if not match:
            continue
        font = bitfont.parse(data)
        if sum(code in font.glyphs for code in range(0x410, 0x450)) < 5:
            continue  # лише цифри
        size, face = int(match[1]), glyphs.inter(glyphs.STYLES[match[2]])
        added = {}
        for letter in sorted(letters | {quote for quote in QUOTES if ord(quote) in font.glyphs}):
            code = ord(letter)
            if code < 0x80 or (code in font.glyphs and letter not in QUOTES):
                continue
            if not face.get_char_index(letter):
                raise SystemExit(f"У шрифті Inter немає символу {letter!r}")
            added[code] = glyphs.render(face, size, code, font.bpp)
        files[name] = bitfont.write(bitfont.Font(font.head, font.glyphs | added))
        verify_font(name, font, bitfont.parse(files[name]), letters)


def verify_font(name: str, old: bitfont.Font, new: bitfont.Font, letters: set[str]) -> None:
    """Старі символи, крім лапок, ті самі піксель у піксель, нові всі на місці."""
    for code, glyph in old.glyphs.items():
        if chr(code) in QUOTES:
            continue
        same_box = new.glyphs[code][:5] == glyph[:5]
        if same_box and new.glyphs[code].data.rstrip(b"\0") == glyph.data.rstrip(b"\0"):
            continue  # у кінці буває доповнення нулями
        same_pixels = bitfont.unpack(new.glyphs[code], old.bpp) == bitfont.unpack(glyph, old.bpp)
        if not (same_box and same_pixels):
            raise ValueError(f"{name}: змінився символ U+{code:04X}")
    missing = [letter for letter in letters if letter != "\n" and ord(letter) not in new.glyphs]
    if missing:
        raise ValueError(f"{name}: бракує {missing}")


def pack(files: dict[str, bytes]) -> bytes:
    """Образ SDFS так, як його пакує виробник: файли з кроком 64 байти, обидві суми в заголовку."""

    def align(size: int) -> int:
        return -(-size // 64) * 64

    def checksum(data: bytes) -> int:
        return sum(struct.unpack_from(f"<{len(data) // 4}I", data)) & 0xFFFFFFFF

    start = align(32 * (len(files) + 1))
    table, body = b"", b""
    for name, data in files.items():
        table += struct.pack("<12sIIIII", name.encode(), start + len(body), len(data), 0, 0, checksum(data))
        body += data + bytes(-len(data) % 64)
    header = struct.pack(
        "<12sIIIII", b"sdfs.bin", len(files), start + len(body), 0, checksum(table), checksum(body)
    )
    return header + table + bytes(start - 32 - len(table)) + body

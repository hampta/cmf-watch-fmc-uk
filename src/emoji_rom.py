"""Усі картинки Twemoji без відтінків шкіри одним блоком для `app.bin`.

    python emoji_rom.py <файл>

Будова блоку (`WP2F`, читає `fw/wp2-core/src/emoji.rs`)::

    заголовок    підпис і сім u32: розмір розпакованого шрифту, розмір покажчика, розмір блоку,
                 кількості (низьких кодів, складених емодзі), розмір картинок, 0
    покажчик     такий самий, як у стоковому файлі emoji.font: код символу, розміри, зсув
    початки      u32 × (N + 1), де в блоці починається кожна картинка
    низькі       u32 × L, одиночні емодзі, нижчі за U+1F300; старший біт: картинка лише після U+FE0F
    складені     {u32 хеш, u32 внутрішній код} × S, за зростанням хешу
    картинки     стиснуті символи (emoji_art)

Стоковий читач знає лише коди від U+1F300, тому нижчі живуть у блоці як `LOW + код`, а складені як
`SEQUENCE + номер`.
"""

import os
import struct
import sys
from multiprocessing import Pool
from pathlib import Path

from wp2apps import emoji

import emoji_art

COLORS = 40

LOW = 0xE0000
SEQUENCE = 0xF0000
FIRST_STOCK_CODE = 0x1F300

SKIN_TONES = range(0x1F3FB, 0x1F400)
REGIONAL_LETTERS = range(0x1F1E6, 0x1F200)  # половинки прапорів
PRIVATE_USE = range(0xE000, 0xF900)  # власні значки Twemoji
FE0F = 0xFE0F

# ці символи є й у текстовому шрифті: картинка лише тоді, коли її просить U+FE0F
TEXT_BY_DEFAULT = "©®‼⁉™↔↕↖↗↘↙〰〽"
ONLY_WITH_FE0F = 0x80000000

# прозорий символ: один колір, піксель, 14 × 64 і ще 3 його повтори
BLANK = bytes([1, 0, 0, 0, 0]) + bytes([0x40 | 63] * 14 + [0x40 | 2])


def main(output: Path) -> None:
    single, composed = find_images()
    output.write_bytes(build(single, composed))


def find_images() -> tuple[dict[int, str], dict[tuple[int, ...], str]]:
    """Файли картинок: одиночні за кодом, складені за послідовністю кодів без U+FE0F."""
    folder = Path(os.environ["TWEMOJI"]) / "assets" / "72x72"
    single: dict[int, str] = {}
    composed: dict[tuple[int, ...], str] = {}
    for path in sorted(folder.iterdir(), key=lambda path: path.name):
        codes = [int(code, 16) for code in path.stem.split("-")]
        if any(code in SKIN_TONES or code in PRIVATE_USE for code in codes):
            continue
        key = tuple(code for code in codes if code != FE0F)
        if len(key) > 1:
            composed[key] = str(path)
        elif key[0] >= 0x80 and key[0] not in REGIONAL_LETTERS:
            single[key[0]] = str(path)  # голі цифри й половинки прапорів лишаються текстом
    return single, composed


def build(single: dict[int, str], composed: dict[tuple[int, ...], str]) -> bytes:
    images: dict[int, str] = {}  # внутрішній код -> файл
    low = []
    for code, path in single.items():
        if code >= FIRST_STOCK_CODE:
            images[code] = path
        else:
            images[LOW + code] = path
            low.append(code | (ONLY_WITH_FE0F if chr(code) in TEXT_BY_DEFAULT else 0))
    sequences = []
    for number, (codes, path) in enumerate(sorted(composed.items())):
        images[SEQUENCE + number] = path
        sequences.append((sequence_hash(codes), SEQUENCE + number))
    if len({value for value, _ in sequences}) != len(sequences):
        raise ValueError("дві послідовності мають однаковий хеш")

    with Pool() as pool:
        art = dict(zip(images, pool.map(pack_image, images.values(), 16), strict=True))
    art |= dict.fromkeys(SKIN_TONES, BLANK)
    if emoji.MISSING not in art:  # сіра рамка замість емодзі, яких немає
        art[emoji.MISSING] = emoji_art.pack(emoji_art.from_watch(emoji.missing()), 4)
    largest = max(len(blob) for blob in art.values())
    if largest > 1024:
        raise ValueError(f"найбільший символ {largest} байтів, а читач бере не більше 1024")

    codes = sorted(art)
    count = len(codes)
    index = emoji.HEAD.pack(0, count)
    starts, pictures = [], bytearray()
    for number, code in enumerate(codes):
        if len(emoji_art.unpack(art[code])) != emoji.GLYPH:
            raise ValueError(f"U+{code:X}: неправильний розмір")
        offset = 16 + 16 * count + number * emoji.GLYPH
        advance = 0 if code in SKIN_TONES else 33
        index += emoji.ENTRY.pack(code, emoji_art.SIDE, emoji_art.SIDE, offset, advance, 7)
        starts.append(len(pictures))
        pictures += art[code]
    starts.append(len(pictures))
    pictures += bytes(-len(pictures) % 4)

    low.sort(key=lambda code: code & ~ONLY_WITH_FE0F)
    sequences.sort()
    body = (
        index
        + struct.pack(f"<{count + 1}I", *starts)
        + struct.pack(f"<{len(low)}I", *low)
        + b"".join(struct.pack("<II", *sequence) for sequence in sequences)
        + bytes(pictures)
    )
    header = b"WP2F" + struct.pack(
        "<7I",
        16 + 16 * count + count * emoji.GLYPH,
        len(index),
        32 + len(body),
        len(low),
        len(sequences),
        len(pictures),
        0,
    )
    print(
        f"Емодзі: {len(single)} одиночних ({len(low)} нижчих за U+1F300) і {len(composed)} складених, "
        f"{len(header + body)} байтів"
    )
    return header + body


def pack_image(path: str) -> bytes:
    return emoji_art.pack(emoji_art.shrink(path), COLORS)


def sequence_hash(codes: tuple[int, ...]) -> int:
    """FNV-1a по кодах символів; так само рахує годинник."""
    value = 0x811C9DC5
    for code in codes:
        value = ((value ^ code) * 0x01000193) & 0xFFFFFFFF
    return value


if __name__ == "__main__":
    main(Path(sys.argv[1]))

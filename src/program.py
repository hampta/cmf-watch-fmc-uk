"""Програма годинника `app.bin`: FMC і зміни до неї.

Адреси дійсні лише для JX402 1.0.0.73 і вказують на місце в пам'яті, куди годинник відображає `app.bin`.
`firmware.put` зупиняє збірку, якщо на місці старих байтів лежить щось інше.
"""

import json
import struct
from pathlib import Path
from typing import NamedTuple

from wp2apps import emoji, firmware

LABEL = "fmcuk"  # Налаштування -> Про годинник -> Версія
MESSAGES_VIEW = 22
UPGRADE_FONTS = (0x101ECD48, 0x101EC220)  # Inter Medium 28 і 32, вшиті в програму
PARTITIONS = {"res.bin": 10, "fonts.bin": 12}  # номери в таблиці версій

LANGUAGE_CODE = "uk"
LANGUAGE_NAME = "Українська"
UPGRADE_TEXTS = (
    "Підключіться до застосунку й оновіть ще раз",
    "Оновлення…",
    "Оновлено успішно",
    "Не вдалося оновити",
)
QUICK_REPLIES = (
    "Не можу говорити. Поговоримо пізніше.",
    "Я на нараді. Подзвоню пізніше.",
    "Не можу говорити. Подзвоніть, будь ласка, пізніше.",
    "Добре",
    "Так",
    "Ні",
    "Дякую",
)


# поля заголовка FMC у порядку uk_fields із main.rs і частини (parts.py), яким вони потрібні
FIELDS = (
    ("applist_layout", {"apps"}),
    ("applist_grid_layout", {"apps"}),
    ("settings_layout", {"apps", "color"}),
    ("gesture", {"workout"}),
    ("key", {"workout", "color"}),
    ("popup", {"alert"}),
    ("buzz", {"alert"}),
    ("shade", {"shade"}),
    ("accent", {"color"}),
    ("music", {"player"}),
    ("music_widget", {"player"}),
    ("charge", {"charge"}),
)


class Stub(NamedTuple):
    """Зібраний код FMC з нашими екранами (kit.py)."""

    code: bytes
    symbols: dict[str, int]

    @classmethod
    def read(cls, folder: Path) -> "Stub":
        return cls((folder / "stub.bin").read_bytes(), json.loads((folder / "kit.json").read_text()))

    def at(self, name: str) -> int:
        """Де в `code` лежить таблиця."""
        return self.symbols[name] - firmware.APP_VBASE - firmware.STUB_OFFSET

    def without(self, chosen: frozenset[str]) -> bytes:
        """Код, у якому замість невибраних екранів ті, що у звичайній FMC."""
        code, plain = bytearray(self.code), self.at("uk_plain")
        offsets = struct.unpack_from(f"<{len(FIELDS)}H", code, self.at("uk_fields"))
        for offset, (name, parts) in zip(offsets, FIELDS, strict=True):
            if not parts & chosen:
                code[offset : offset + 4] = code[plain + offset : plain + offset + 4]
            elif name == "settings_layout" and not parts <= chosen:
                variant = self.at("uk_settings") + 4 * ("color" in chosen)
                code[offset : offset + 4] = code[variant : variant + 4]
        return bytes(code)


def build(
    stock: bytes, partitions: dict[str, bytes], stub: Stub, emoji_rom: bytes, chosen: frozenset[str]
) -> bytes:
    """`app.bin` із FMC і вибраними частинами, що приймає саме ці розділи."""
    emoji.rom = lambda data: data  # блок уже готовий (emoji_rom.py), пакувати його не треба
    rom = emoji_rom if "emoji" in chosen else None
    app = bytearray(firmware.patch(stock, stub.without(chosen), weak=350, label=LABEL, emoji=rom))
    put_upgrade_fonts(app, stub.symbols)
    if "ukrainian" in chosen:
        put_texts(app, stub.symbols)
    if rom:
        put_emoji(app, stub.symbols)
    if "workout" in chosen:
        # екран згас: стокова функція веде на циферблат, наша спершу перевіряє, чи не триває тренування
        ours = stub.symbols["uk_timeout"] | 1
        firmware.put(app, 0x1005E174, struct.pack("<I", 0x1005D969), struct.pack("<I", ours))
    if "messages" in chosen:
        put_messages(app, stub.symbols)
    if "color" in chosen:
        put_pointer(app, *firmware.ACCENT_FACES)  # FMC ставить сюди пастельні кольори прошивки Ember
    if "dates" in chosen:
        day_before_month(app)
    if "monday" in chosen:
        week_from_monday(app)
    for name, content in partitions.items():
        expect(app, PARTITIONS[name], content)
    firmware.fix_acth(app)
    firmware.check_acth(app)
    return bytes(app)


# --- читання й запис ----------------------------------------------------------


def read_pointer(app: bytearray, address: int) -> int:
    return struct.unpack_from("<I", app, address - firmware.APP_VBASE)[0]


def put_pointer(app: bytearray, address: int, value: int) -> None:
    old = struct.pack("<I", read_pointer(app, address))
    firmware.put(app, address, old, struct.pack("<I", value))


def read_text(app: bytearray, address: int) -> str:
    start = address - firmware.APP_VBASE
    return app[start : app.index(0, start)].decode()


def put_code(app: bytearray, address: int, old: str, new: str) -> None:
    """Замінює інструкції, записані півсловами так, як їх друкує objdump."""

    def assemble(halfwords: str) -> bytes:
        return b"".join(int(word, 16).to_bytes(2, "little") for word in halfwords.split())

    firmware.put(app, address, assemble(old), assemble(new))


def put_same_size(app: bytearray, address: int, old: str, new: str) -> None:
    """Замінює текст на місці. Новий не довший за старий."""
    before = old.encode() + b"\0"
    firmware.put(app, address, before, new.encode().ljust(len(before), b"\0"))


# --- тексти в самій програмі --------------------------------------------------


class TextRoom:
    """Місце під нові тексти: байти старих болгарських і запас `wp2_texts` у коді FMC."""

    def __init__(self, app: bytearray):
        self.app = app
        self.free: list[list[int]] = []

    def add(self, start: int, end: int) -> None:
        self.free.append([start, end])

    def reclaim(self, start: int, end: int) -> None:
        """Старі тексти на цьому проміжку більше не потрібні."""
        base = firmware.APP_VBASE
        self.app[start - base : end - base] = bytes(end - start)
        self.add(start, end)

    def store(self, text: str) -> int:
        """Кладе текст у найтісніше місце, де він поміщається, і повертає адресу."""
        data = text.encode() + b"\0"
        fitting = [span for span in self.free if span[1] - span[0] >= len(data)]
        if not fitting:
            raise ValueError(f"немає місця для {text!r}")
        span = min(fitting, key=lambda span: span[1] - span[0])
        start = span[0] - firmware.APP_VBASE
        self.app[start : start + len(data)] = data
        span[0] += len(data)
        return span[0] - len(data)


def put_texts(app: bytearray, symbols: dict[str, int]) -> None:
    """Тексти, які лежать не у файлі мови, а у програмі. На кожен вказує один покажчик."""
    upgrade = [0x101EC3A0 + 4 * i for i in range(len(UPGRADE_TEXTS))]
    replies = [0x101F40D8 + 4 * i for i in range(len(QUICK_REPLIES))]
    name = 0x101F3F24
    for pointer, text in ((upgrade[1], "Надграждане..."), (replies[3], "Добре"), (name, "Български")):
        if read_text(app, read_pointer(app, pointer)) != text:
            raise ValueError(f"{pointer:#x}: там не {text!r}")
    texts = dict(zip(upgrade, UPGRADE_TEXTS, strict=True))
    texts[name] = LANGUAGE_NAME
    texts |= zip(replies, QUICK_REPLIES, strict=True)

    # англійські в усіх мовах: світовий час, бали руху, захід сонця
    hours = [0x10085FD8, 0x10085FDC, 0x10085FE0, 0x10085FE4]
    for pointer in hours:
        text = read_text(app, read_pointer(app, pointer))
        if not text.endswith(" hrs"):
            raise ValueError(f"{pointer:#x}: там {text!r}")
        texts[pointer] = text.removesuffix("hrs") + "год"
    for pointer, old, new in (
        (0x10087F9C, "%d Min", "%d хв"),
        (0x10088428, "4 Min", "4 хв"),
        (0x10080864, "Sunset", "Захід сонця"),
    ):
        if read_text(app, read_pointer(app, pointer)) != old:
            raise ValueError(f"{pointer:#x}: там не {old!r}")
        texts[pointer] = new

    texts[weak_vibration(app)] = "Слабка"

    room = TextRoom(app)
    room.reclaim(0x10209196, 0x1020925D)  # оновлення й назва мови
    room.reclaim(0x1022524A, 0x10225317)  # швидкі відповіді; між ними пʼять байтів списку іншої мови
    room.reclaim(0x1022531C, 0x10225334)
    room.reclaim(0x102191B8, 0x102191EC)  # світовий час
    spare = symbols["wp2_texts"]
    room.add(spare, spare + 256)
    for pointer, text in sorted(texts.items(), key=lambda item: -len(item[1].encode())):
        put_pointer(app, pointer, room.store(text))

    put_same_size(app, 0x10218D44, "/ %'d Mins", "/ %'d хв")
    put_same_size(app, 0x10218D71, "/30 Mins ", "/30 хв ")
    put_same_size(app, 0x102405FB, "Text", "--")  # напис, поки екран не має даних (рівень стресу)
    put_same_size(app, 0x10224997, "bg", LANGUAGE_CODE)  # код мови, він же кінець імені файла


def weak_vibration(app: bytearray) -> int:
    """Покажчик на підпис рівня вібрації, який додає FMC: слово лежить одразу за ним."""
    end = app.index(b"Weak\0", firmware.WEAK_FORMAT + 16 - firmware.APP_VBASE)
    pointer = firmware.APP_VBASE + end - 8
    if read_text(app, read_pointer(app, pointer)) != "Weak":
        raise ValueError("підпис слабкої вібрації не там, де очікувалося")
    return pointer


def put_upgrade_fonts(app: bytearray, symbols: dict[str, int]) -> None:
    """Екран оновлення не читає шрифтів із ресурсів, бо вони саме переписуються. Два його власні мають лише
    літери стокових текстів, без «і», «я», «щ». Чого в них немає, LVGL шукає в наступному шрифті (fallback).
    """
    for i, font in enumerate(UPGRADE_FONTS):
        ours = read_pointer(app, symbols["uk_upgrade_fonts"] + 4 * i)
        firmware.put(app, font + 24, bytes(4), struct.pack("<I", ours))


# --- сповіщення ---------------------------------------------------------------


def put_messages(app: bytearray, symbols: dict[str, int]) -> None:
    """Екран 22 (список) і вікно 0x105 (нове повідомлення) малює firmware/fmcuk/wp2-stub/src/messages.rs."""
    start, end = (
        read_pointer(app, pointers[0])
        for pointers in (firmware.VIEW_START_LITERALS, firmware.VIEW_END_LITERALS)
    )
    for address in range(start, end, firmware.VIEW_RECORD.size):
        name, _, presenter, *rest = firmware.VIEW_RECORD.unpack_from(app, address - firmware.APP_VBASE)
        if rest[1] == MESSAGES_VIEW:
            if presenter != 0x10071B6D:
                raise ValueError(f"список сповіщень малює {presenter:#x}")
            record = firmware.VIEW_RECORD.pack(name, symbols["uk_messages"] | 1, 0, *rest)
            start = address - firmware.APP_VBASE
            app[start : start + len(record)] = record
            break
    else:
        raise ValueError("немає екрана зі списком сповіщень")
    window = struct.pack("<I", 0x1006A7A1), struct.pack("<I", symbols["uk_message_box"] | 1)
    firmware.put(app, 0x100014E4, *window)


# --- емодзі -------------------------------------------------------------------


def put_emoji(app: bytearray, symbols: dict[str, int]) -> None:
    """Підключає до стокового читача емодзі функції з fw/wp2-stub/src/emoji.rs."""

    def redirect(address: int, old: int, new: str) -> None:
        call = firmware.thumb_bl
        firmware.put(app, address, call(address, old), call(address, symbols[new] & ~1))

    # покажчик на всі картинки лишається у флеші: пам'ять під нього не виділяється і не звільняється
    redirect(0x10182A20, 0x101825C4, "wp2_emoji_index")
    for address in (0x10182AD4, 0x10182AE2, 0x10182BB2):
        redirect(address, 0x10182694, "wp2_emoji_index_free")

    # _lv_txt_encoded_next у LVGL: наступний символ тексту, тепер разом зі складеними емодзі
    stock_next = 0x101CC815
    firmware.put(
        app, 0x102574F7, struct.pack("<I", stock_next), struct.pack("<I", symbols["wp2_txt_next"] | 1)
    )


# --- дати й тиждень -----------------------------------------------------------


def day_before_month(app: bytearray) -> None:
    """30.12 замість 12/30, 12.2026 замість 2026/12.

    Кожен екран бере день і місяць з тієї самої структури часу, тож досить поміняти місцями два читання.
    """
    for address, old, new in (
        (0x10203B47, "%02u/%02u", "%02u.%02u"),
        (0x10216853, "%02d/%02d", "%02d.%02d"),
        (0x102186BD, "%d/%02d", "%d.%02d"),
        (0x1021832A, "%02u/%02u %s", "%02u.%02u %s"),
        (0x10203BCC, "%04u/%02u", "%02u.%04u"),
    ):
        put_same_size(app, address, old, new)

    # %02u.%02u
    put_code(app, 0x1005F926, "f89d 2008 f89d 3007", "f89d 2007 f89d 3008")
    put_code(app, 0x1005FD6C, "f894 31bf f894 21c0", "f894 31c0 f894 21bf")
    put_code(app, 0x100A12F4, "f89d 3007 f89d 2008", "f89d 3008 f89d 2007")
    # %02d.%02d
    put_code(app, 0x1006EC6C, "f89d 300f", "f89d 3010")
    put_code(app, 0x1006EC7C, "f89d 3010", "f89d 300f")
    put_code(app, 0x10076692, "f89d 3013", "f89d 3014")
    put_code(app, 0x1007669E, "f89d 3014", "f89d 3013")
    put_code(app, 0x1007CCCC, "f89d 3027", "f89d 3028")
    put_code(app, 0x1007CCD8, "f89d 3028", "f89d 3027")
    # тут числа ще потрібні для порівняння, тож міняються регістри перед самим друком
    put_code(app, 0x10099114, "9200 4a04 e7f7 bf00", "9300 4613 4a03 e7f6")
    # %d.%02d; перше місце додає до місяця одиницю
    put_code(app, 0x1007FE1E, "f89d 3210 f89d 220f 3301", "f89d 2210 f89d 320f 3201")
    put_code(app, 0x10085E2C, "f89d 300f", "f89d 3010")
    put_code(app, 0x10085E36, "f89d 3010", "f89d 300f")
    # %02u.%02u %s
    put_code(app, 0x1007D34E, "f89d 302f f89d 2030", "f89d 3030 f89d 202f")
    put_code(app, 0x100AFC1C, "f89d 4010 f89d 800f", "f89d 400f f89d 8010")
    # %02u.%04u, заголовок календаря
    put_code(app, 0x10060202, "2304 f44f 62fd", "2204 f44f 63fd")
    put_code(app, 0x1006045A, "f89d 300c f8bd 200e", "f89d 200c f8bd 300e")


def week_from_monday(app: bytearray) -> None:
    """Тиждень із понеділка в календарі та у виборі днів будильника."""
    # календар: стовпець першого числа, потім сірі стовпці 5 і 6 замість 0 і 6 у заголовку й у днях
    put_code(app, 0x1006042C, "3507", "3506")
    put_code(app, 0x1006024E, "b10f 2f06 d104", "2f04 dd05 bf00")
    put_code(app, 0x1006051A, "d002 f1b8 0f06 d11d", "bf00 f1b8 0f04 dd1d")
    # літери заголовка: сім текстів, неділя стає останньою
    letters = 0x101EB2CC
    start = letters - firmware.APP_VBASE
    old = bytes(app[start : start + 7 * 4])
    firmware.put(app, letters, old, old[4:] + old[:4])

    # будильник: біти днів (1 понеділок, 0x40 неділя) і номери назв для рядів із трьох і чотирьох кнопок
    for address, old_bytes, new_bytes in (
        (0x102040ED, "40 01 02", "01 02 04"),
        (0x102040F1, "08 02 03", "02 03 04"),
        (0x10063280, "04 08 10 20", "08 10 20 40"),
        (0x10063284, "04 05 06 07", "05 06 07 08"),
    ):
        firmware.put(app, address, bytes.fromhex(old_bytes), bytes.fromhex(new_bytes))


# --- версія ресурсів ----------------------------------------------------------


def expect(app: bytearray, partition: int, content: bytes) -> None:
    """Записує версію нового розділу. Якщо вона не збігається, годинник просить оновитися ще раз."""
    address = firmware.res_entry(app, partition) + 4
    old = read_pointer(app, address)
    put_pointer(app, address, old & 0x80000000 | version(content))


def version(content: bytes) -> int:
    """Рахується зі вмісту, тож оновлення бачить кожну зміну."""
    return firmware.res_e_version(content)

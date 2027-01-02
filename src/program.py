"""Програма годинника `app.bin`: FMC і зміни до неї.

Адреси дійсні лише для JX402 1.0.0.73 і вказують на місце в пам'яті, куди годинник відображає `app.bin`.
`firmware.put` зупиняє збірку, якщо на місці старих байтів лежить щось інше.
"""

import json
import re
import struct
from collections.abc import Sequence
from pathlib import Path
from typing import NamedTuple

from wp2apps import emoji, firmware

import parts

LABEL = "fmcuk"  # Налаштування -> Про годинник -> Версія
MESSAGES_VIEW = 22
TIMER_VIEW = 0x61
FLASHLIGHT_VIEW = 0x86
UPGRADE_FONTS = (0x101ECD48, 0x101EC220)  # Inter Medium 28 і 32, вшиті в програму
PARTITIONS = {"res.bin": 10, "fonts.bin": 12}  # номери в таблиці версій
EMOJI_EXT_MAX = 143_360  # 140 КБ картинок у /NAND:C/emoji28.font, звільняє ~140 КБ у app.bin

# Відповідає wp2_core::accent::COLORS (0 = як у циферблата, 1..=8 = готові кольори, 0x80 = свій)
ACCENT_PRESETS = (
    ("0", "Як у циферблата", "#ff4a1c"),
    ("1", "Помаранчевий", "#ff4419"),
    ("2", "Червоний", "#ff4f6a"),
    ("3", "Бурштиновий", "#ffb000"),
    ("4", "Зелений", "#3dd68c"),
    ("5", "Бірюзовий", "#22cfe0"),
    ("6", "Синій", "#6aa2ff"),
    ("7", "Фіолетовий", "#b892ff"),
    ("8", "Рожевий", "#ff7fd0"),
)


def parse_accent(spec: str | None) -> tuple[int, int]:
    """Перетворює `None`/preset/`#RRGGBB` у пару `(choice, rgb565)` для `uk_default_accent`."""
    if not spec or spec == "1":
        return 1, 0
    if spec in ("0", "face"):
        return 0, 0
    if spec.isdigit() and 1 <= int(spec) <= 8:
        return int(spec), 0
    raw = spec.lstrip("#")
    if len(raw) == 6 and all(ch in "0123456789abcdefABCDEF" for ch in raw):
        r, g, b = int(raw[0:2], 16), int(raw[2:4], 16), int(raw[4:6], 16)
        rgb565 = ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)
        return 0x80, rgb565
    raise ValueError(f"невідомий колір акценту: {spec!r}")


DEFAULT_ALERT_SOUND = (0x03, 2, 2)  # Ballistic+Threat, Night 23-07, Med


def parse_alert_sound(spec: str | None) -> tuple[int, int, int]:
    """Перетворює `'triggers,when,vol'` (напр. `'3,2,2'`) у кортеж для `uk_default_sound`."""
    if not spec:
        return DEFAULT_ALERT_SOUND
    raw = spec.split(",")
    if len(raw) != 3 or not all(p.isdigit() for p in raw):
        raise ValueError(f"невірний формат звуку тривоги: {spec!r}")
    triggers, when, vol = (int(p) for p in raw)
    if not (0 <= triggers <= 15 and 0 <= when <= 4 and 1 <= vol <= 3):
        raise ValueError(f"значення звуку тривоги поза межами: {spec!r}")
    return triggers, when, vol


ALERT_CHANNELS_MAX = 128
ALERT_CITY_MAX = 64


def _encode_list(spec: str | None, limit: int, label: str) -> bytes:
    """Кодує список рядків (розділених комою, `;` або переносом) у фіксований нульований буфер."""
    if not spec:
        return bytes(limit)
    names = [part.strip() for part in re.split(r"[\n,;]+", spec) if part.strip()]
    if not names:
        return bytes(limit)
    raw = "\n".join(names).encode("utf-8")
    if len(raw) >= limit:
        raise ValueError(f"{label} задовгі ({len(raw)} із {limit - 1} байтів)")
    return raw + bytes(limit - len(raw))


def encode_alert_channels(spec: str | None) -> bytes:
    return _encode_list(spec, ALERT_CHANNELS_MAX, "назви каналів")


def encode_alert_city(spec: str | None) -> bytes:
    return _encode_list(spec, ALERT_CITY_MAX, "назви міст")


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
    ("settings_layout", {"apps", "color", "alert", "alert_sound"}),
    ("gesture", {"workout", "lock", "alert", "alert_sound", "bg_timer"}),
    ("key", {"workout", "color", "lock", "alert", "alert_sound", "bg_timer"}),
    ("popup", {"alert", "alert_sound", "history", "power"}),
    ("buzz", {"alert", "alert_sound", "history", "bg_timer"}),
    ("shade", {"shade"}),
    ("accent", {"color"}),
    ("music", {"player"}),
    ("music_widget", {"player"}),
    ("charge", {"charge"}),
)


def split_emoji(rom: bytes, ext_max: int = EMOJI_EXT_MAX) -> tuple[bytes, bytes]:
    """Виносить хвіст `WP2F.data` (до `ext_max` байтів) в окремий файл `/NAND:C/emoji28.font`.

    Повертає `(скорочений_rom_для_app, ext_для_fonts)`. Таблиця індексу лишається в XIP-флеші.
    """
    if rom[:4] != b"WP2F":
        raise ValueError("невідомий формат emoji.rom")
    size, head, total, low, seqs, data_len, ext_len = struct.unpack_from("<7I", rom, 4)
    if ext_len != 0 or total != len(rom):
        raise ValueError("emoji.rom уже розділено або пошкоджено")
    ext = min(ext_max, data_len) & ~3
    inline = rom[: len(rom) - ext]
    ext_bytes = rom[len(rom) - ext :]
    header = b"WP2F" + struct.pack("<7I", size, head, len(inline), low, seqs, data_len - ext, len(ext_bytes))
    return header + inline[32:], ext_bytes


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

    def without(
        self,
        chosen: frozenset[str],
        accent: str | None = None,
        alert_sound: str | None = None,
        alert_channels: str | None = None,
        alert_city: str | None = None,
    ) -> bytes:
        """Код із невибраними частинами зі звичайної FMC та записаними прапорцями збірки."""
        code, plain = bytearray(self.code), self.at("uk_plain")
        offsets = struct.unpack_from(f"<{len(FIELDS)}H", code, self.at("uk_fields"))
        for offset, (_, need) in zip(offsets, FIELDS, strict=True):
            if not need & chosen:
                code[offset : offset + 4] = code[plain + offset : plain + offset + 4]
        struct.pack_into("<I", code, self.at("uk_chosen"), parts.mask(chosen))
        choice, rgb565 = parse_accent(accent)
        struct.pack_into("<BBH", code, self.at("uk_default_accent"), choice, 0, rgb565)
        trig, when, vol = parse_alert_sound(alert_sound)
        struct.pack_into("<BBBB", code, self.at("uk_default_sound"), trig, when, vol, 0)
        ch_buf = encode_alert_channels(alert_channels)
        ch_at = self.at("uk_alert_channels")
        code[ch_at : ch_at + len(ch_buf)] = ch_buf
        city_buf = encode_alert_city(alert_city)
        city_at = self.at("uk_alert_city")
        code[city_at : city_at + len(city_buf)] = city_buf
        return bytes(code)


def build(
    stock: bytes,
    partitions: dict[str, bytes],
    stub: Stub,
    emoji_rom: bytes | None,
    chosen: frozenset[str],
    replies: Sequence[str] | None = None,
    accent: str | None = None,
    alert_sound: str | None = None,
    alert_channels: str | None = None,
    alert_city: str | None = None,
) -> bytes:
    """`app.bin` із FMC і вибраними частинами, що приймає саме ці розділи."""
    emoji.rom = lambda data: data  # блок уже готовий (emoji_rom.py), пакувати його не треба
    rom = emoji_rom if "emoji" in chosen else None
    app = bytearray(
        firmware.patch(
            stock,
            stub.without(chosen, accent, alert_sound, alert_channels, alert_city),
            weak=350,
            label=LABEL,
            emoji=rom,
        )
    )
    put_state(app)
    put_upgrade_fonts(app, stub.symbols)
    if "ukrainian" in chosen:
        put_texts(app, stub.symbols, replies)
    if rom:
        put_emoji(app, stub.symbols)
    if {"workout", "lock"} & chosen:
        # екран згас: спершу закриває оверлей поверх тренування чи таймера
        ours = stub.symbols["uk_timeout"] | 1
        firmware.put(app, 0x1005E174, struct.pack("<I", 0x1005D969), struct.pack("<I", ours))
    if "messages" in chosen:
        put_messages(app, stub.symbols)
    if "bg_timer" in chosen:
        put_timer(app, stub.symbols)
    if "flashlight" in chosen:
        put_flashlight(app, stub.symbols)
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
            raise ValueError(f"немає місця для {text!r}: скоротіть текст")
        span = min(fitting, key=lambda span: span[1] - span[0])
        start = span[0] - firmware.APP_VBASE
        self.app[start : start + len(data)] = data
        span[0] += len(data)
        return span[0] - len(data)


def text_room_bytes(replies: Sequence[str] | None = None) -> int:
    """Скільки байтів займають вибрані швидкі відповіді разом із завершальними нулями."""
    chosen = replies if replies is not None else QUICK_REPLIES
    return sum(len(text.encode()) + 1 for text in chosen)


def put_texts(app: bytearray, symbols: dict[str, int], replies: Sequence[str] | None = None) -> None:
    """Тексти, які лежать не у файлі мови, а у програмі. На кожен вказує один покажчик."""
    upgrade = [0x101EC3A0 + 4 * i for i in range(len(UPGRADE_TEXTS))]
    reply_ptrs = [0x101F40D8 + 4 * i for i in range(len(QUICK_REPLIES))]
    chosen_replies = tuple(replies) if replies is not None else QUICK_REPLIES
    if len(chosen_replies) != len(QUICK_REPLIES) or any(not r.strip() or "\x00" in r for r in chosen_replies):
        raise ValueError("потрібно рівно 7 непорожніх швидких відповідей без нуль-байтів")
    name = 0x101F3F24
    for pointer, text in ((upgrade[1], "Надграждане..."), (reply_ptrs[3], "Добре"), (name, "Български")):
        if read_text(app, read_pointer(app, pointer)) != text:
            raise ValueError(f"{pointer:#x}: там не {text!r}")
    texts = dict(zip(upgrade, UPGRADE_TEXTS, strict=True))
    texts[name] = LANGUAGE_NAME
    texts |= zip(reply_ptrs, chosen_replies, strict=True)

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
    room.add(spare, spare + 384)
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
    """Екран оновлення не читає шрифтів із ресурсів, бо вони саме переписуються."""
    for i, font in enumerate(UPGRADE_FONTS):
        ours = read_pointer(app, symbols["uk_upgrade_fonts"] + 4 * i)
        firmware.put(app, font + 24, bytes(4), struct.pack("<I", ours))


def put_state(app: bytearray) -> None:
    """Купа ресурсів на 256 байтів коротша: там стан наших екранів (UK_RAM у layout.rs)."""
    for address in (0x10188508, 0x10188588, 0x101885F4):
        old, new = firmware.HEAP_NEW, firmware.HEAP_NEW - 0x100
        firmware.put(app, address, struct.pack("<I", old), struct.pack("<I", new))


# --- заміна записів у VIEW_TABLE ----------------------------------------------


def replace_view(app: bytearray, view_id: int, expected_presenter: int, symbol: int, title: str) -> None:
    start, end = (
        read_pointer(app, pointers[0])
        for pointers in (firmware.VIEW_START_LITERALS, firmware.VIEW_END_LITERALS)
    )
    for address in range(start, end, firmware.VIEW_RECORD.size):
        name, _, presenter, *rest = firmware.VIEW_RECORD.unpack_from(app, address - firmware.APP_VBASE)
        if rest[1] == view_id:
            if presenter != expected_presenter:
                raise ValueError(f"{title} малює {presenter:#x}, очікувалося {expected_presenter:#x}")
            record = firmware.VIEW_RECORD.pack(name, symbol | 1, 0, *rest)
            at = address - firmware.APP_VBASE
            app[at : at + len(record)] = record
            return
    raise ValueError(f"немає екрана {title} ({view_id:#x})")


def put_messages(app: bytearray, symbols: dict[str, int]) -> None:
    """Екран 22 (список) і вікно 0x105 (нове повідомлення) малює firmware/fmcuk/wp2-stub/src/messages.rs."""
    replace_view(app, MESSAGES_VIEW, 0x10071B6D, symbols["uk_messages"], "сповіщення")
    window = struct.pack("<I", 0x1006A7A1), struct.pack("<I", symbols["uk_message_box"] | 1)
    firmware.put(app, 0x100014E4, *window)


def put_flashlight(app: bytearray, symbols: dict[str, int]) -> None:
    """Екран 0x86 (ліхтарик) малює firmware/fmcuk/wp2-stub/src/flashlight.rs."""
    replace_view(app, FLASHLIGHT_VIEW, 0x10089BBD, symbols["uk_flashlight"], "ліхтарик")


def put_timer(app: bytearray, symbols: dict[str, int]) -> None:
    """Екран 0x61 (фоновий таймер) малює firmware/fmcuk/wp2-stub/src/timer.rs."""
    replace_view(app, TIMER_VIEW, 0x1008BD65, symbols["uk_timer"], "таймер")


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
    """30.12 замість 12/30, 12.2026 замість 2026/12, 30.12.2026 замість 2026/12/30.

    Кожен екран бере день і місяць (і рік) з тієї самої структури часу, тож досить поміняти місцями читання.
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
    # %02u.%02u.%04u, календар циклу (рядки 170, 172, 174): міняємо день (u8 [sp+0x1a]) і рік (u16 [sp+0x1c])
    put_code(app, 0x1006958E, "f89d 301a", "f8bd 301c")
    put_code(app, 0x1006959E, "f8bd 201c", "f89d 201a")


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

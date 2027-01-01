"""Частини прошивки. Кожну можна вимкнути; тоді на її місці звичайна FMC або стокова прошивка."""

from typing import NamedTuple


class Part(NamedTuple):
    name: str
    group: str
    title: str
    about: str
    needs: str = ""  # без цієї частини не працює


PARTS = (
    Part("messages", "Сповіщення", "Нові сповіщення", "Список-барабан, розмова, «Прочитано»"),
    Part(
        "alert",
        "Сповіщення",
        "Вібрація й колір тривоги",
        "Балістика, КАБ, БПЛА, тривога й відбій, також у «Не турбувати»",
    ),
    Part(
        "otp",
        "Сповіщення",
        "Коди підтвердження",
        "Виносить 2FA/SMS-код великими цифрами на початок повідомлення",
        "messages",
    ),
    Part(
        "history",
        "Сповіщення",
        "Більша історія й антиспам",
        "До 40 сповіщень замість 10 і захист від дублікатів",
        "messages",
    ),
    Part(
        "workout",
        "Сповіщення",
        "Оверлеї поверх тренування й таймера",
        "Змах угору — сповіщення, униз — шторка без зупинки",
        "messages",
    ),
    Part(
        "disconnect",
        "Сповіщення",
        "Обрив звʼязку з телефоном",
        "Сповіщення й подвійна вібрація, коли телефон відʼєднався",
    ),
    Part(
        "shade",
        "Екрани",
        "Нова шторка",
        "Яскравість, ліхтарик, DND, памʼять AOD і «Не гасити» на 5/15 хв",
    ),
    Part(
        "flashlight",
        "Екрани",
        "Нічний ліхтарик",
        "Білий, теплий і червоний кольори, яскравість коліщатком",
    ),
    Part("player", "Екрани", "Новий плеєр", "Назва пісні й гучність, зокрема коліщатком"),
    Part("charge", "Екрани", "Екран зарядки", "Великий годинник і кільце заряду"),
    Part("apps", "Екрани", "Застосунки у списку програм", "Довге натискання ховає зайве"),
    Part("color", "Екрани", "Свій колір", "8 готових кольорів і плавний вибір відтінку коліщатком"),
    Part(
        "lock",
        "Екрани",
        "Блокування й подвійне натискання",
        "Додає блокування від води/рукавів, сповіщення й таймер",
    ),
    Part("ukrainian", "Мова й дати", "Українська мова", "На місці болгарської, разом із точковим шрифтом"),
    Part("dates", "Мова й дати", "Дата 30.12", "Замість 12/30, зокрема у календарі циклу"),
    Part("monday", "Мова й дати", "Тиждень із понеділка", "У календарі та в повторах будильника"),
    Part("emoji", "Додатки", "Більше емодзі", "1922 картинки, зокрема прапори"),
    Part("loader", "Додатки", "App Loader", "Поставиться сам, якщо на годиннику немає новішого"),
)

# Біти мають збігатися з `PART_*` у fw/wp2-stub/src/uk.rs
BITS: dict[str, int] = {
    "messages": 1 << 0,
    "alert": 1 << 1,
    "otp": 1 << 2,
    "history": 1 << 3,
    "workout": 1 << 4,
    "disconnect": 1 << 5,
    "shade": 1 << 6,
    "flashlight": 1 << 7,
    "player": 1 << 8,
    "charge": 1 << 9,
    "apps": 1 << 10,
    "color": 1 << 11,
    "lock": 1 << 12,
    "ukrainian": 1 << 13,
    "dates": 1 << 14,
    "monday": 1 << 15,
    "emoji": 1 << 16,
    "loader": 1 << 17,
}

ALL = frozenset(part.name for part in PARTS)
assert set(BITS) == ALL


def mask(chosen: frozenset[str]) -> int:
    value = 0
    for name in chosen:
        value |= BITS[name]
    return value


def check(chosen: frozenset[str]) -> frozenset[str]:
    if unknown := chosen - ALL:
        raise ValueError(f"немає таких частин: {', '.join(sorted(unknown))}")
    for part in PARTS:
        if part.name in chosen and part.needs and part.needs not in chosen:
            raise ValueError(f"{part.name} не працює без {part.needs}")
    return chosen

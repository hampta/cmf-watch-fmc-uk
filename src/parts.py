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
        "Вібрація на тривогу",
        "Довга на тривогу, коротка на відбій, також у «Не турбувати»",
    ),
    Part(
        "workout",
        "Сповіщення",
        "Сповіщення під час тренування",
        "Змах угору чи вниз, тренування триває",
        "messages",
    ),
    Part("shade", "Екрани", "Нова шторка", "Яскравість, ліхтарик, «Не турбувати», пошук телефона, заряд"),
    Part("player", "Екрани", "Новий плеєр", "Назва пісні й гучність, зокрема коліщатком"),
    Part("charge", "Екрани", "Екран зарядки", "Великий годинник і кільце заряду"),
    Part("apps", "Екрани", "Застосунки у списку програм", "Довге натискання ховає зайве"),
    Part("color", "Екрани", "Свій колір", "Вибір акценту: Налаштування → Колір"),
    Part("ukrainian", "Мова й дати", "Українська мова", "На місці болгарської"),
    Part("dates", "Мова й дати", "Дата 30.12", "Замість 12/30"),
    Part("monday", "Мова й дати", "Тиждень із понеділка", "У календарі та в повторах будильника"),
    Part("emoji", "Додатки", "Більше емодзі", "1922 картинки, зокрема прапори"),
    Part("loader", "Додатки", "App Loader", "Поставиться сам, якщо на годиннику немає новішого"),
)
ALL = frozenset(part.name for part in PARTS)


def check(chosen: frozenset[str]) -> frozenset[str]:
    if unknown := chosen - ALL:
        raise ValueError(f"немає таких частин: {', '.join(sorted(unknown))}")
    for part in PARTS:
        if part.name in chosen and part.needs and part.needs not in chosen:
            raise ValueError(f"{part.name} не працює без {part.needs}")
    return chosen

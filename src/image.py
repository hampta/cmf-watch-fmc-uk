"""Збирає образ зі стокового: усе в пам'яті, тож працює і в терміналі (build.py), і в браузері (web/)."""

import hashlib
import zlib
from collections.abc import Callable, Sequence
from typing import NamedTuple

from wp2apps import firmware

import parts
import program
import resources
import typeface
from container import Container

STOCK_SHA256 = "30903fc8ce6db4f8860bb554366635db3d2bcbb2d43827b3b50fbbac22b59353"
CHUNK = 0x8000


class Kit(NamedTuple):
    """Зібране заздалегідь, однакове для всіх."""

    stub: program.Stub
    emoji: bytes  # emoji_rom.py
    loader: bytes  # пакет App Loader


def build(
    stock: bytes,
    kit: Kit,
    chosen: frozenset[str] = parts.ALL,
    fonts: typeface.Fonts | None = None,
    say: Callable[[str], None] = print,
    changes: dict[int, str] | None = None,
    replies: Sequence[str] | None = None,
    accent: str | None = None,
    alert_sound: str | None = None,
    alert_channels: str | None = None,
    alert_city: str | None = None,
) -> bytes:
    """`chosen`: назви частин із parts.py. `fonts`: шрифти замість Inter.

    `changes`: свої тексти замість тих, що в text/uk.txt, за номером. `replies`: 7 швидких відповідей.
    `accent`, `alert_sound`, `alert_channels`, `alert_city`: типові колір, звук, канали й місто тривоги (program.py).
    """
    parts.check(chosen)
    if hashlib.sha256(stock).hexdigest() != STOCK_SHA256:
        raise ValueError("це не стоковий образ JX402 1.0.0.73")
    say("Розпаковую образ")
    outer = Container(stock)
    inner = Container(outer.unpacked("TEMP.bin"))
    old = {name: outer.unpacked(name) for name in program.PARTITIONS}

    inline_emoji, emoji_ext = program.split_emoji(kit.emoji) if "emoji" in chosen else (None, None)

    say("Малюю літери")
    new = {
        "res.bin": resources.build(old["res.bin"], chosen, kit.loader, fonts, changes, replies),
        "fonts.bin": resources.notification_font(old["fonts.bin"], fonts, emoji_ext, chosen),
    }
    say("Збираю програму")
    app = program.build(
        inner.parts["app.bin"],
        new,
        kit.stub,
        inline_emoji,
        chosen,
        replies,
        accent,
        alert_sound,
        alert_channels,
        alert_city,
    )
    for name, size, limit in (
        ("app.bin", len(app), firmware.NOR_APP_SIZE),
        *((name, len(new[name]), resources.PARTITION_SIZE) for name in new),
    ):
        say(f"{name}: {size} з {limit} байтів")
        if size > limit:
            raise ValueError(f"{name} завеликий: {size} з {limit} байтів")

    say("Стискаю")
    inner.put("app.bin", app, orig_size=len(app), checksum=zlib.crc32(app))
    temp = firmware.xz_chunks(inner.pack())
    # у стоковому образі всі три поля TEMP.bin описують стиснуті байти
    outer.put("TEMP.bin", temp, orig_size=len(temp), checksum=zlib.crc32(temp))
    for name, content in new.items():
        outer.put(
            name,
            firmware.xz_chunks(content, CHUNK),
            orig_size=len(content),
            checksum=zlib.crc32(content),
            version=firmware.res_version(app, program.PARTITIONS[name]),
        )
    image = outer.pack()

    say("Перевіряю")
    result = Container(image)
    if Container(result.unpacked("TEMP.bin")).parts["app.bin"] != app:
        raise ValueError("програма в образі не та, що зібрана")
    if any(result.unpacked(name) != content for name, content in new.items()):
        raise ValueError("ресурси в образі не ті, що зібрані")
    return image

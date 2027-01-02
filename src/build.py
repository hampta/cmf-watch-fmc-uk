"""Збирає образ оновлення в терміналі.

    python build.py <тека> <стоковий образ> <куди> [--fonts тека] [--without частина,частина]

У теці лежать `kit.json` і `stub.bin` (kit.py), `emoji.rom` (emoji_rom.py) і `loader.wp2app` (App Loader).
Зі шрифтами текст на годиннику моноширинний: Iosevka й JetBrains Mono.
"""

import argparse
from pathlib import Path

import image
import parts
import program
import typeface


def main() -> None:
    arguments = argparse.ArgumentParser()
    arguments.add_argument("folder", type=Path)
    arguments.add_argument("stock", type=Path)
    arguments.add_argument("output", type=Path)
    arguments.add_argument("--fonts", type=Path)
    arguments.add_argument("--without", default="")
    arguments.add_argument("--accent", default=None)
    arguments.add_argument("--alert-sound", default=None)
    arguments.add_argument("--alert-channels", default=None)
    arguments.add_argument("--alert-city", default=None)
    options = arguments.parse_args()
    folder = options.folder
    kit = image.Kit(
        program.Stub.read(folder),
        (folder / "emoji.rom").read_bytes(),
        (folder / "loader.wp2app").read_bytes(),
    )
    chosen = parts.ALL - set(filter(None, options.without.split(",")))
    fonts = typeface.mono(options.fonts) if options.fonts else None
    options.output.write_bytes(
        image.build(
            options.stock.read_bytes(),
            kit,
            parts.check(chosen),
            fonts,
            accent=options.accent,
            alert_sound=options.alert_sound,
            alert_channels=options.alert_channels,
            alert_city=options.alert_city,
        )
    )


if __name__ == "__main__":
    main()

"""Збирає образ оновлення.

    python build.py <тека> [<тека зі шрифтами>]

У теці мають лежати `emoji.rom` (emoji_rom.py) і `loader.wp2app` (App Loader); туди ж потрапляють
`res.bin`, `app.bin` і `fmc-ukr.bin`. Зі шрифтами текст на годиннику моноширинний (typeface.py), тоді є ще
`fonts.bin`.
"""

import sys
import tempfile
import zlib
from pathlib import Path

from wp2apps import cli, firmware, paths

import program
import resources

CHUNK = 0x8000


def main(folder: Path, fonts: Path | None = None) -> None:
    partitions = {"res.bin": resources.build((folder / "loader.wp2app").read_bytes(), fonts)}
    if fonts:
        partitions["fonts.bin"] = resources.notification_font(fonts)
    app = program.build(partitions, (folder / "emoji.rom").read_bytes(), folder / "stub.bin")
    (folder / "app.bin").write_bytes(app)
    print(f"app.bin: {len(app)} з {firmware.NOR_APP_SIZE} байтів")
    for name, content in partitions.items():
        (folder / name).write_bytes(content)
        print(f"{name}: {len(content)} байтів")
    print(pack_image(app, partitions, folder / "fmc-ukr.bin"))


def pack_image(app: bytes, partitions: dict[str, bytes], output: Path) -> str:
    """Стоковий образ із новими `app.bin` і розділами. Повертає висновок перевірки fwkit."""
    with tempfile.TemporaryDirectory() as temporary:
        folder = Path(temporary)
        with_app = cli.ota_image(paths.firmware(), app, folder)
        parts = folder / "parts"
        paths.fwkit("unpack", with_app, parts)
        for name, content in partitions.items():
            packed = firmware.xz_chunks(content, CHUNK)
            (parts / "parts" / f"{name}.part").write_bytes(packed)
            cli._edit_xml(
                parts / "ota.xml",
                name,
                file_size=len(packed),
                orig_size=len(content),
                checksum=zlib.crc32(content),
                version=firmware.res_version(app, program.PARTITIONS[name]),
            )
        image = folder / "image.bin"
        paths.fwkit("pack", parts, image)
        output.write_bytes(firmware.fix_aota_crc(image.read_bytes()))
    return paths.fwkit("verify", output).strip()


if __name__ == "__main__":
    main(*(Path(argument).resolve() for argument in sys.argv[1:]))

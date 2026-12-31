"""Збирає образ оновлення.

    python build.py <тека>

У теці має лежати `emoji.rom` (emoji_rom.py); туди ж потрапляють `res.bin`, `app.bin` і `fmc-ukr.bin`.
"""

import sys
import tempfile
import zlib
from pathlib import Path

from wp2apps import cli, firmware, paths

import program
import resources

CHUNK = 0x8000


def main(folder: Path) -> None:
    res = resources.build()
    (folder / "res.bin").write_bytes(res)
    app = program.build(res, (folder / "emoji.rom").read_bytes(), folder / "stub.bin")
    (folder / "app.bin").write_bytes(app)
    print(f"app.bin: {len(app)} з {firmware.NOR_APP_SIZE} байтів")
    print(f"res.bin: {len(res)} з {resources.PARTITION_SIZE} байтів")
    print(pack_image(app, res, folder / "fmc-ukr.bin"))


def pack_image(app: bytes, res: bytes, output: Path) -> str:
    """Стоковий образ із новими `app.bin` та `res.bin`. Повертає висновок перевірки fwkit."""
    with tempfile.TemporaryDirectory() as temporary:
        folder = Path(temporary)
        with_app = cli.ota_image(paths.firmware(), app, folder)
        parts = folder / "parts"
        paths.fwkit("unpack", with_app, parts)
        packed = firmware.xz_chunks(res, CHUNK)
        (parts / "parts" / "res.bin.part").write_bytes(packed)
        cli._edit_xml(
            parts / "ota.xml",
            "res.bin",
            file_size=len(packed),
            orig_size=len(res),
            checksum=zlib.crc32(res),
            version=firmware.res_version(app, program.RESOURCES_ID),
        )
        image = folder / "image.bin"
        paths.fwkit("pack", parts, image)
        output.write_bytes(firmware.fix_aota_crc(image.read_bytes()))
    return paths.fwkit("verify", output).strip()


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())

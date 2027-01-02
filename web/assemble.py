"""Код Python одним архівом і шрифти сайту (викликає build.sh)."""

import hashlib
import json
import shutil
import subprocess
import sys
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

OURS = (
    "container",
    "dotfont",
    "glyphs",
    "image",
    "parts",
    "program",
    "resources",
    "strings",
    "typeface",
    "watchfaces",
)
SDK = ("__init__", "aboutlabel", "bitfont", "emoji", "firmware", "icon")
RAW = "https://raw.githubusercontent.com/google/fonts"


def main(web: Path, sdk: Path, site: Path, cache: Path, commit: str) -> None:
    source = web.parent
    with zipfile.ZipFile(site / "python.zip", "w", zipfile.ZIP_DEFLATED) as archive:
        for name in OURS:
            archive.write(source / "src" / f"{name}.py", f"src/{name}.py")
        for name in SDK:
            archive.write(sdk / "src/wp2apps" / f"{name}.py", f"web/wp2apps/{name}.py")
        archive.write(source / "text/uk.txt", "text/uk.txt")
        for path in sorted((web / "python").glob("*.py")):
            archive.write(path, f"web/{path.name}")

    for style in ("Light", "Regular", "Medium"):
        find = ["fc-match", "-f", "%{file}", f"Inter:style={style}"]
        path = Path(subprocess.run(find, capture_output=True, text=True, check=True).stdout)
        if path.name != f"Inter-{style}.otf":
            raise SystemExit(f"Немає шрифту Inter {style}: встановіть fonts-inter")
        shutil.copy(path, site / "fonts" / path.name)

    fonts = json.loads((web / "fonts.json").read_text())
    for font in fonts:
        files = {}
        for weight, (path, sha256) in font["files"].items():
            name = Path(path).name.split("[")[0].removesuffix(".ttf") + ".ttf"
            local = cache / name
            if not local.exists():
                urllib.request.urlretrieve(f"{RAW}/{commit}/ofl/{urllib.parse.quote(path)}", local)
            if hashlib.sha256(local.read_bytes()).hexdigest() != sha256:
                local.unlink()
                raise SystemExit(f"{name}: не той файл")
            shutil.copy(local, site / "fonts" / name)
            files[weight] = f"fonts/{name}"
        font["files"] = files

    sys.path.insert(0, str(source / "src"))
    sys.path.insert(0, str(sdk / "src"))
    import parts
    import program

    catalog = {
        "parts": [part._asdict() for part in parts.PARTS],
        "fonts": fonts,
        "replies": list(program.QUICK_REPLIES),
        "accents": [{"id": i, "name": n, "hex": h} for i, n, h in program.ACCENT_PRESETS],
    }
    (site / "catalog.json").write_text(json.dumps(catalog, ensure_ascii=False))


if __name__ == "__main__":
    main(*(Path(argument) for argument in sys.argv[1:5]), sys.argv[5])

"""Готує зібраний код FMC для program.py.

    python kit.py <elf> <тека>

Пише `stub.bin` і `kit.json` з адресами функцій і таблиць, на які посилається program.py.
"""

import json
import subprocess
import sys
from pathlib import Path


def main(elf: Path, folder: Path) -> None:
    subprocess.run(["llvm-objcopy", "-O", "binary", elf, folder / "stub.bin"], check=True)
    listing = subprocess.run(["llvm-nm", elf], capture_output=True, text=True, check=True).stdout
    symbols = {}
    for line in listing.splitlines():
        address, _, name = line.split(" ", 2)
        if name.startswith(("uk_", "wp2_")):
            symbols[name] = int(address, 16)
    (folder / "kit.json").write_text(json.dumps(symbols))


if __name__ == "__main__":
    main(*(Path(argument).resolve() for argument in sys.argv[1:]))

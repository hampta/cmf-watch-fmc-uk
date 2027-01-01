"""Готує зібраний код FMC для program.py.

    python kit.py <elf> <тека>

Пише `stub.bin` і `kit.json` з адресами функцій і таблиць, на які посилається program.py.
"""

import json
import subprocess
import sys
from pathlib import Path


def main(elf: Path, folder: Path) -> None:
    sections = subprocess.run(["llvm-size", "-A", elf], capture_output=True, text=True, check=True).stdout
    for line in sections.splitlines():
        cols = line.split()
        if len(cols) >= 2 and cols[0] in (".bss", ".data") and int(cols[1]) != 0:
            raise SystemExit(f"{elf.name}: секція {cols[0]} не порожня ({cols[1]} байтів)")
    subprocess.run(["llvm-objcopy", "-O", "binary", elf, folder / "stub.bin"], check=True)
    listing = subprocess.run(["llvm-nm", elf], capture_output=True, text=True, check=True).stdout
    symbols = {}
    for line in listing.splitlines():
        parts = line.split()
        if len(parts) >= 3 and parts[2].startswith(("uk_", "wp2_")):
            symbols[parts[2]] = int(parts[0], 16)
    (folder / "kit.json").write_text(json.dumps(symbols))


if __name__ == "__main__":
    main(*(Path(argument).resolve() for argument in sys.argv[1:]))

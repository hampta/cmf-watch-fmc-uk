"""Шрифти для екранів, які малює сам код FMC: швидких налаштувань, плеєра, зарядки, сповіщень, вибору кольору.

    python panel_fonts.py <fw/wp2-stub/src> <теки з кодом...>

Замінює в `font/tables.rs` літери Google Sans Flex (без кирилиці) на Inter. Щоб шрифти не займали зайвого,
туди потрапляють лише символи з текстів цих екранів. Значки лишаються, як були.
"""

import re
import sys
from pathlib import Path

import freetype

import glyphs
import program

TEXT_SIZES = (24, 28, 32)
CLOCK_SIZE = 104  # години й хвилини на екрані зарядки
SCREENS = (
    "shade.rs",
    "music.rs",
    "charge.rs",
    "color.rs",
    "messages.rs",
    "update.rs",
    "flashlight.rs",
    "ble.rs",
    "key.rs",
    "alert.rs",
    "workout.rs",
    "history.rs",
    "threats.rs",
    "timer.rs",
    "sound.rs",
)
ALWAYS = "0123456789%:,.-!?+/~()<>DN "


def main(stub: Path, *folders: Path) -> None:
    codes = sorted(set(map(ord, ALWAYS)) | letters(stub, *folders))
    tables = stub / "font/tables.rs"
    source = tables.read_text()
    offsets = ", ".join(str(code - 0x20) for code in codes)
    blocks = [f"pub static TEXT_CODES: [u16; {len(codes)}] = [{offsets}];\n"]
    face = glyphs.inter("Medium")
    for size in TEXT_SIZES:
        blocks.append(table(tables.parent, f"G{size}", face, size, codes))
    blocks.append(table(tables.parent, "CLOCK", face, CLOCK_SIZE, list(range(ord("0"), ord("9") + 1))))
    head, icons = source.split("pub static", 1)[0], source[source.index("pub static ICON44_PX") :]
    tables.write_text(head + "\n".join(blocks) + "\n" + icons)


def letters(*folders: Path) -> set[int]:
    """Символи з текстів цих екранів і екрана оновлення, без значків (приватна область Unicode)."""
    found = {ord(c) for text in program.UPGRADE_TEXTS for c in text}
    for folder in folders:
        for name in SCREENS:
            if (folder / name).exists():
                code = re.sub(r"//.*", "", (folder / name).read_text())
                for text in re.findall(r'"([^"]*)"', code):
                    found |= {ord(c) for c in re.sub(r"\\u\{\w+\}|\\.", "", text)}
    return {code for code in found if code > 0x7F and not 0xE000 <= code < 0xF900}


def table(folder: Path, name: str, face: freetype.Face, size: int, codes: list[int]) -> str:
    """Таблиця символів у форматі fmt_txt з LVGL 8.3: 4 біти на піксель, без вирівнювання рядків."""
    face.set_pixel_sizes(0, size)
    pixels, rows = b"", ["[0, 0]"]  # символу 0 у LVGL немає
    for code in codes:
        face.load_char(chr(code), glyphs.LOAD_FLAGS)
        slot, bitmap = face.glyph, face.glyph.bitmap
        advance = round(slot.linearHoriAdvance / 65536 * 16)
        bottom = slot.bitmap_top - bitmap.rows
        box = bitmap.width | bitmap.rows << 8 | (slot.bitmap_left & 0xFF) << 16 | (bottom & 0xFF) << 24
        rows.append(f"[{len(pixels) | advance << 20:#x}, {box:#x}]")
        pixels += pack(bitmap)
    (folder / f"{name.lower()}.a4").write_bytes(pixels)
    lines = "\n".join("    " + ", ".join(rows[i : i + 6]) + "," for i in range(0, len(rows), 6))
    return (
        f'pub static {name}_PX: [u8; {len(pixels)}] = *include_bytes!("{name.lower()}.a4");\n'
        f"pub static {name}: [[u32; 2]; {len(rows)}] = [\n{lines}\n];\n"
    )


def pack(bitmap: freetype.Bitmap) -> bytes:
    values = [
        (bitmap.buffer[y * bitmap.pitch + x] * 15 + 127) // 255
        for y in range(bitmap.rows)
        for x in range(bitmap.width)
    ]
    values += [0] * (len(values) % 2)
    return bytes(high << 4 | low for high, low in zip(values[::2], values[1::2], strict=True))


if __name__ == "__main__":
    main(*(Path(argument).resolve() for argument in sys.argv[1:]))

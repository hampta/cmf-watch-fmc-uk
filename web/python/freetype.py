"""Та частина freetype-py, яка потрібна src/glyphs.py і src/typeface.py, поверх freetype.wasm (worker.js)."""

from types import SimpleNamespace

import _freetype

FT_LOAD_RENDER = 1 << 2
FT_LOAD_NO_HINTING = 1 << 1
FT_LOAD_TARGET_LIGHT = 1 << 16
FT_FACE_FLAG_MULTIPLE_MASTERS = 1 << 8


class Face:
    def __init__(self, source):
        data = open(source, "rb").read() if isinstance(source, str) else source.read()
        self.handle = _freetype.open(data)
        if not self.handle:
            raise ValueError("це не файл шрифту, який можна прочитати (потрібен TTF або OTF)")
        self.axis = _freetype.weightAxis(self.handle).to_py()
        self.face_flags = FT_FACE_FLAG_MULTIPLE_MASTERS if self.axis else 0
        self.glyph = None

    def get_char_index(self, letter: str) -> int:
        return _freetype.charIndex(self.handle, ord(letter))

    def get_variation_info(self):
        """Лише насиченість: решту осей freetype.wasm сам лишає звичайними."""
        low, usual, high = self.axis
        return SimpleNamespace(axes=[SimpleNamespace(tag="wght", minimum=low, default=usual, maximum=high)])

    def set_var_design_coords(self, coords) -> None:
        self.check(_freetype.setWeight(self.handle, round(coords[0])))

    def set_pixel_sizes(self, width: int, height: int) -> None:
        self.check(_freetype.pixelSizes(self.handle, width, height))

    def set_char_size(self, size: int) -> None:
        self.check(_freetype.charSize(self.handle, size))

    def load_char(self, letter: str, flags: int) -> None:
        loaded = _freetype.loadChar(self.handle, ord(letter), flags)
        self.check(loaded.error)
        bitmap = SimpleNamespace(
            width=loaded.width, rows=loaded.rows, pitch=loaded.pitch, buffer=loaded.pixels.to_bytes()
        )
        self.glyph = SimpleNamespace(
            bitmap=bitmap,
            bitmap_left=loaded.left,
            bitmap_top=loaded.top,
            linearHoriAdvance=loaded.advance,
            metrics=SimpleNamespace(horiBearingY=loaded.bearing),
        )

    @staticmethod
    def check(error: int) -> None:
        if error:
            raise ValueError(f"FreeType: помилка {error:#x}")

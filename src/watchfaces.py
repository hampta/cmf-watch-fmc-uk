"""Українізація підписів днів тижня на стокових циферблатах (`local274.wfc`, `local275.wfc`, `local280.wfc`).

Працює повністю в памʼяті без зовнішніх залежностей (лише FreeType через `glyphs.py`), тож однаково
виконується і в терміналі, і в браузері через Pyodide. Розмір кожного `.wfc` та його заголовок/футер
не змінюються.
"""

import struct

import glyphs
import typeface

WEEKDAYS_SUN0 = ("НД", "ПН", "ВТ", "СР", "ЧТ", "ПТ", "СБ")
WEEKDAYS_MON0 = ("ПН", "ВТ", "СР", "ЧТ", "ПТ", "СБ", "НД")

# Значення тегу 0x61 (список 7 картинок для джерела 0x18 — день тижня)
LOCAL280_SPANS = ((0, 55), (62, 118), (125, 180), (187, 243), (250, 305), (312, 368), (375, 430))


def lz4_decompress(src: bytes) -> bytes:
    """Розпаковує сирий LZ4-блок (без кадру)."""
    out = bytearray()
    i, n = 0, len(src)
    while i < n:
        token = src[i]
        i += 1
        lit = token >> 4
        if lit == 15:
            while i < n:
                b = src[i]
                i += 1
                lit += b
                if b != 255:
                    break
        out.extend(src[i : i + lit])
        i += lit
        if i >= n:
            break
        offset = src[i] | (src[i + 1] << 8)
        i += 2
        if offset == 0 or offset > len(out):
            raise ValueError(f"пошкоджений LZ4 offset {offset}")
        mlen = (token & 15) + 4
        if (token & 15) == 15:
            while i < n:
                b = src[i]
                i += 1
                mlen += b
                if b != 255:
                    break
        start = len(out) - offset
        for k in range(mlen):
            out.append(out[start + k])
    return bytes(out)


def _emit_len(out: bytearray, extra: int) -> None:
    while extra >= 255:
        out.append(255)
        extra -= 255
    out.append(extra)


def lz4_compress(raw: bytes, plain: int = 0) -> bytes:
    """Компактний LZ4-блок із хеш-таблицею 4-байтових збігів (сумісний зі стоковим декодером).

    `plain`: скільки перших байтів не стискати, щоб дібрати потрібний розмір.
    """
    n = len(raw)
    out = bytearray()
    if n < 13:
        lit = n
        out.append(min(lit, 15) << 4)
        if lit >= 15:
            _emit_len(out, lit - 15)
        out.extend(raw)
        return bytes(out)

    table = [-1] * 16384
    anchor = 0
    pos = plain
    limit = n - 12

    while pos <= limit:
        seq = raw[pos : pos + 4]
        h = (struct.unpack_from("<I", seq)[0] * 2654435761 >> 18) & 0x3FFF
        ref = table[h]
        table[h] = pos
        if ref >= 0 and pos - ref <= 0xFFFF and raw[ref : ref + 4] == seq:
            mlen = 4
            max_m = n - 5 - pos
            while mlen < max_m and raw[ref + mlen] == raw[pos + mlen]:
                mlen += 1
            lit = pos - anchor
            tok = (min(lit, 15) << 4) | min(mlen - 4, 15)
            out.append(tok)
            if lit >= 15:
                _emit_len(out, lit - 15)
            out.extend(raw[anchor:pos])
            out.extend(struct.pack("<H", pos - ref))
            if mlen - 4 >= 15:
                _emit_len(out, mlen - 4 - 15)
            pos += mlen
            anchor = pos
            if pos <= limit:
                seq2 = struct.unpack_from("<I", raw, pos - 2)[0]
                table[(seq2 * 2654435761 >> 18) & 0x3FFF] = pos - 2
        else:
            pos += 1

    lit = n - anchor
    out.append(min(lit, 15) << 4)
    if lit >= 15:
        _emit_len(out, lit - 15)
    out.extend(raw[anchor:n])
    return bytes(out)


def _find_weekday_list(wfc: bytes) -> tuple[int, int, tuple[int, ...]]:
    """Знаходить `(idx61, base_offset, 7 довжин)` для джерела 0x18 (день тижня)."""
    top_len = struct.unpack_from("<H", wfc, 0x25)[0]
    hdr = wfc[: 0x24 + 3 + top_len]
    pos = 0
    while True:
        idx = hdr.find(b"\x61\x07\x00", pos)
        if idx == -1:
            raise ValueError("не знайдено список 7 картинок дня тижня")
        ctx = hdr[max(0, idx - 8) : idx]
        if b"\x18\x00" in ctx:
            base = struct.unpack_from("<I", hdr, idx + 3)[0]
            lens = struct.unpack_from("<7H", hdr, idx + 7)
            return idx, base, lens
        pos = idx + 1


def _render_alpha(face, size: int, text: str, w: int, h: int) -> bytearray:
    """Рендерить центрований текст у буфер альфи `w * h` (`0..255`)."""
    face.set_pixel_sizes(0, size)
    placed = []
    pen_x = 0
    max_top = -100
    min_bot = 100
    for ch in text:
        face.load_char(ch, glyphs.LOAD_FLAGS)
        slot = face.glyph
        bm = slot.bitmap
        placed.append(
            (pen_x + slot.bitmap_left, slot.bitmap_top, bm.width, bm.rows, bm.pitch, bytes(bm.buffer))
        )
        pen_x += round(slot.linearHoriAdvance / 65536)
        max_top = max(max_top, slot.bitmap_top)
        min_bot = min(min_bot, slot.bitmap_top - bm.rows)

    total_w = pen_x
    total_h = max(1, max_top - min_bot)
    ox = (w - total_w) // 2
    oy = (h - total_h) // 2 + max_top

    buf = bytearray(w * h)
    for lx, top, bw, bh, pitch, bdata in placed:
        dx0 = ox + lx
        dy0 = oy - top
        for y in range(bh):
            dy = dy0 + y
            if not 0 <= dy < h:
                continue
            for x in range(bw):
                dx = dx0 + x
                if not 0 <= dx < w:
                    continue
                val = bdata[y * pitch + x]
                di = dy * w + dx
                if val > buf[di]:
                    buf[di] = val
    return buf


def _rgb565_blend(bg: int, fg: int, alpha: int) -> int:
    br, bgc, bb = (bg >> 11) & 0x1F, (bg >> 5) & 0x3F, bg & 0x1F
    fr, fgc, fb = (fg >> 11) & 0x1F, (fg >> 5) & 0x3F, fg & 0x1F
    inv = 255 - alpha
    r = (br * inv + fr * alpha + 127) // 255
    g = (bgc * inv + fgc * alpha + 127) // 255
    b = (bb * inv + fb * alpha + 127) // 255
    return (r << 11) | (g << 5) | b


def _pack_img(cf: int, w: int, h: int, raw_px: bytes, plain: int = 0) -> bytes:
    packed = lz4_compress(raw_px, plain)
    if lz4_decompress(packed) != raw_px:
        raise ValueError("картинка стиснулася з помилкою")
    h0 = cf | (w << 10) | (h << 21)
    return struct.pack("<II", h0, len(packed)) + packed


def _patch_wfc(wfc: bytes, render_fn) -> bytes:
    idx61, base, orig_lens = _find_weekday_list(wfc)
    orig_total = sum(orig_lens)
    out = bytearray(wfc)

    blobs: list[bytes] = []
    off = base
    for i, ln in enumerate(orig_lens):
        h0, h1 = struct.unpack_from("<II", wfc, off)
        cf, w, h = h0 & 0x1F, (h0 >> 10) & 0x7FF, (h0 >> 21) & 0x7FF
        orig_px = lz4_decompress(wfc[off + 8 : off + 8 + h1])
        new_px = render_fn(i, cf, w, h, orig_px)
        blobs.append(_pack_img(cf, w, h, new_px))
        off += ln

    # картинки у файлі йдуть одна за одною, тож вільне місце теж має бути картинкою: заголовок і нулі
    for plain in range(1, 400):
        if (gap := orig_total - sum(map(len, blobs))) == 0 or gap >= 8:
            break
        blobs[-1] = _pack_img(cf, w, h, new_px, plain)
    new_total = sum(len(b) for b in blobs)
    if new_total > orig_total:
        raise ValueError(f"нові підписи днів завеликі: {new_total} > {orig_total}")

    cursor = base
    for i, blob in enumerate(blobs):
        out[cursor : cursor + len(blob)] = blob
        struct.pack_into("<H", out, idx61 + 7 + 2 * i, len(blob))
        cursor += len(blob)
    if cursor < base + orig_total:
        gap = base + orig_total - cursor
        out[cursor : base + orig_total] = struct.pack("<II", 0, gap - 8) + bytes(gap - 8)

    if len(out) != len(wfc) or out[:0x24] != out[-0x24:]:
        raise ValueError("порушено цілісність .wfc")
    return bytes(out)


def _pick_face(fonts: typeface.Fonts | None):
    if fonts and fonts.text:
        return fonts.text.face(500)
    return glyphs.inter("Medium")


def _localize_simple_alpha(wfc: bytes, face, size: int) -> bytes:
    """`local274.wfc` (Sun Circle): cf=5, білий текст із прозорим тлом."""

    def render(i: int, cf: int, w: int, h: int, _orig: bytes) -> bytes:
        assert cf == 5
        alpha = _render_alpha(face, size, WEEKDAYS_SUN0[i], w, h)
        px = bytearray(w * h * 3)
        for p, a in enumerate(alpha):
            if a:
                px[p * 3] = 0xFF
                px[p * 3 + 1] = 0xFF
                px[p * 3 + 2] = a
        return bytes(px)

    return _patch_wfc(wfc, render)


def _localize_simple_rgb565(wfc: bytes, face, size: int) -> bytes:
    """`local275.wfc` (SlopeTime): cf=4, білий текст на чорному тлі."""

    def render(i: int, cf: int, w: int, h: int, _orig: bytes) -> bytes:
        assert cf == 4
        alpha = _render_alpha(face, size, WEEKDAYS_SUN0[i], w, h)
        px = bytearray(w * h * 2)
        for p, a in enumerate(alpha):
            if a:
                c = _rgb565_blend(0x0000, 0xFFFF, a)
                px[p * 2] = c & 0xFF
                px[p * 2 + 1] = c >> 8
        return bytes(px)

    return _patch_wfc(wfc, render)


def _localize_pills(wfc: bytes, face, size: int) -> bytes:
    """`local280.wfc` (Multifunction): cf=5, 7 капсул (ПН..НД), активна світла (0xCEBC), решта темні."""
    _, base, _ = _find_weekday_list(wfc)
    h0, h1 = struct.unpack_from("<II", wfc, base)
    w0, h0_px = (h0 >> 10) & 0x7FF, (h0 >> 21) & 0x7FF
    template = lz4_decompress(wfc[base + 8 : base + 8 + h1])
    # зберігаємо точну альфа-маску скруглених капсул зі стокового зображення
    pill_alpha = bytes(template[p * 3 + 2] for p in range(w0 * h0_px))

    label_alphas = []
    for si, (x0, x1) in enumerate(LOCAL280_SPANS):
        sw = x1 - x0 + 1
        label_alphas.append((x0, sw, _render_alpha(face, size, WEEKDAYS_MON0[si], sw, h0_px)))

    def render(i: int, cf: int, w: int, h: int, _orig: bytes) -> bytes:
        assert cf == 5 and w == w0 and h == h0_px
        active = (i - 1) % 7
        px = bytearray(w * h * 3)
        # копіюємо альфу капсул
        for p in range(w * h):
            px[p * 3 + 2] = pill_alpha[p]
        for si, (x0, sw, lbuf) in enumerate(label_alphas):
            bg, fg = (0xCEBC, 0x0000) if si == active else (0x0000, 0x4228)
            for y in range(h):
                row_off = y * w
                lrow_off = y * sw
                for lx in range(sw):
                    p = row_off + x0 + lx
                    a = lbuf[lrow_off + lx]
                    c = _rgb565_blend(bg, fg, a) if a else bg
                    px[p * 3] = c & 0xFF
                    px[p * 3 + 1] = c >> 8
        return bytes(px)

    return _patch_wfc(wfc, render)


def localize(files: dict[str, bytes], fonts: typeface.Fonts | None = None) -> None:
    """Оновлює підписи днів тижня у `local274.wfc`, `local275.wfc`, `local280.wfc` прямо в `files`."""
    face = _pick_face(fonts)
    handlers = (
        ("local274.wfc", lambda d: _localize_simple_alpha(d, face, 26)),
        ("local275.wfc", lambda d: _localize_simple_rgb565(d, face, 22)),
        ("local280.wfc", lambda d: _localize_pills(d, face, 12)),
    )
    for name, fn in handlers:
        if name in files:
            files[name] = fn(files[name])

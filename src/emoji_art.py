"""Картинка Twemoji -> стиснутий символ 30 × 30.

Стиснутий символ::

    u8               кількість кольорів, до 64
    3 байти × N      палітра, пікселі ARGB6666 годинника
    команди          пікселі рядок за рядком:
        00iiiiii     піксель кольору i
        01nnnnnn     попередній піксель ще n + 1 разів
        1nnnnnnn     n + 1 пікселів такі, як над ними

Розпаковує його `fw/wp2-core/src/emoji.rs` у cmf-watch-sdk.
"""

import numpy as np
from PIL import Image

SIDE = 30
MAX_REPEAT = 64
MAX_COPY = 128


def pack(pixels: np.ndarray, colors: int) -> bytes:
    """Стиснутий символ із картинки 30 × 30 × RGBA (6 бітів на канал), не більш як `colors` кольорів."""
    palette, indices = quantize(pixels, colors)
    head = bytes([len(palette)])
    for red, green, blue, alpha in palette.tolist():
        head += (alpha << 18 | red << 12 | green << 6 | blue).to_bytes(3, "little")
    return head + encode(indices.tolist())


def shrink(path: str) -> np.ndarray:
    """Картинка 30 × 30 × RGBA, 6 бітів на канал, усереднена за площею."""
    rgba = np.asarray(Image.open(path).convert("RGBA"), dtype=np.float64) / 255
    # усереднювати можна лише кольори, помножені на прозорість
    premultiplied = np.dstack([rgba[..., :3] * rgba[..., 3:], rgba[..., 3]])
    for axis in (0, 1):
        weights = area_weights(premultiplied.shape[axis])
        premultiplied = np.moveaxis(np.tensordot(weights, premultiplied, (1, axis)), 0, axis)
    alpha = premultiplied[..., 3:]
    rgb = np.where(alpha > 1e-6, premultiplied[..., :3] / np.maximum(alpha, 1e-6), 0)
    return np.clip(np.rint(np.dstack([rgb, alpha[..., 0]]) * 63), 0, 63).astype(int)


def area_weights(size: int) -> np.ndarray:
    """Яку частку кожного з `size` пікселів накриває кожен із 30 нових."""
    weights = np.zeros((SIDE, size))
    for i in range(SIDE):
        low, high = i * size / SIDE, (i + 1) * size / SIDE
        for j in range(int(low), min(size, int(np.ceil(high)))):
            weights[i, j] = min(high, j + 1) - max(low, j)
    return weights / weights.sum(1, keepdims=True)


def quantize(pixels: np.ndarray, colors: int) -> tuple[np.ndarray, np.ndarray]:
    """Палітра (RGBA, 6 бітів на канал) і номер кольору для кожного пікселя."""
    flat = pixels.reshape(-1, 4).copy()
    flat[flat[:, 3] <= 1] = 0
    unique, inverse, counts = np.unique(flat, axis=0, return_inverse=True, return_counts=True)
    inverse = inverse.reshape(-1)
    if len(unique) <= colors:
        return unique, inverse

    points = np.column_stack([unique[:, :3] * unique[:, 3:] / 63.0, unique[:, 3] * 1.0])
    centers = farthest_points(points, counts, colors)
    for _ in range(12):  # уточнення за Ллойдом
        nearest = distances(points, centers).argmin(1)
        for k in range(colors):
            mine = nearest == k
            if mine.any():
                centers[k] = np.average(points[mine], axis=0, weights=counts[mine])
    nearest = distances(points, centers).argmin(1)

    used = np.unique(nearest)
    centers, nearest = centers[used], np.searchsorted(used, nearest)
    alpha = centers[:, 3:]
    rgb = np.where(alpha > 0.01, centers[:, :3] * 63 / np.maximum(alpha, 0.01), 0)
    palette = np.clip(np.rint(np.column_stack([rgb, alpha])), 0, 63).astype(int)
    palette[palette[:, 3] == 0] = 0
    return palette, nearest[inverse]


def farthest_points(points: np.ndarray, counts: np.ndarray, number: int) -> np.ndarray:
    """Початкова палітра: щоразу колір, найдальший від уже взятих; часті кольори важать більше."""
    weights = counts**0.6
    chosen = [int(np.argmax(counts))]
    gap = ((points - points[chosen[0]]) ** 2).sum(1)
    while len(chosen) < number:
        chosen.append(int(np.argmax(gap * weights)))
        gap = np.minimum(gap, ((points - points[chosen[-1]]) ** 2).sum(1))
    return points[chosen].copy()


def distances(points: np.ndarray, centers: np.ndarray) -> np.ndarray:
    return ((points[:, None] - centers[None]) ** 2).sum(2)


def encode(indices: list[int]) -> bytes:
    """Найкоротший запис: для кожного пікселя з кінця вибирається команда, з якою решта коротша."""
    total = len(indices)
    cost = [0] * (total + 1)
    choice: list[tuple[str, int]] = [("literal", 1)] * total
    for i in range(total - 1, -1, -1):
        cost[i] = 1 + cost[i + 1]
        for command, length in (
            ("repeat", repeat_length(indices, i)),
            ("copy", copy_length(indices, i)),
        ):
            if length and 1 + cost[i + length] < cost[i]:
                cost[i] = 1 + cost[i + length]
                choice[i] = (command, length)

    out, i = bytearray(), 0
    while i < total:
        command, length = choice[i]
        if command == "literal":
            out.append(indices[i])
        elif command == "repeat":
            out.append(0x40 | length - 1)
        else:
            out.append(0x80 | length - 1)
        i += length
    return bytes(out)


def repeat_length(indices: list[int], i: int) -> int:
    length = 0
    while i and i + length < len(indices) and length < MAX_REPEAT:
        if indices[i + length] != indices[i - 1]:
            break
        length += 1
    return length


def copy_length(indices: list[int], i: int) -> int:
    length = 0
    while i >= SIDE and i + length < len(indices) and length < MAX_COPY:
        if indices[i + length] != indices[i + length - SIDE]:
            break
        length += 1
    return length


def unpack(data: bytes) -> bytes:
    """Пікселі символу, 3 байти кожен: те саме, що робить годинник. Потрібно для перевірки."""
    count = data[0]
    palette = [data[1 + 3 * i : 4 + 3 * i] for i in range(count)]
    indices: list[int] = []
    for command in data[1 + 3 * count :]:
        if command < 0x40:
            indices.append(command)
        elif command < 0x80:
            indices += [indices[-1]] * (command - 0x3F)
        else:
            for _ in range(command - 0x7F):
                indices.append(indices[-SIDE])
    if len(indices) != SIDE * SIDE:
        raise ValueError(f"{len(indices)} пікселів замість {SIDE * SIDE}")
    return b"".join(palette[i] for i in indices)


def from_watch(data: bytes) -> np.ndarray:
    """Пікселі годинника (3 байти кожен) у вигляді, який приймає `pack`."""
    raw = np.frombuffer(data, np.uint8).reshape(-1, 3).astype(int)
    value = raw[:, 0] | raw[:, 1] << 8 | raw[:, 2] << 16
    channels = [value >> 12 & 63, value >> 6 & 63, value & 63, value >> 18]
    return np.column_stack(channels).reshape(SIDE, SIDE, 4)

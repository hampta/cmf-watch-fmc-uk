"""Файли мов годинника, `/NAND:A/bt_watch.<мова>`.

Будова файла::

    "RES\\x19"        підпис
    u16              кількість текстів
    10 байтів        решта заголовка, переноситься як є
    16 байтів × N    {u32 зсув, u16 довжина, u8 вид, char назва[9]}
    тексти           UTF-8 із нулем у кінці
"""

import struct
from typing import NamedTuple

MAGIC = b"RES\x19"
HEADER_SIZE = 16
ENTRY_SIZE = 16


class Entry(NamedTuple):
    name: bytes  # "STR1", "STR2", … доповнені нулями
    kind: int
    text: bytes  # разом із нулем у кінці


def parse(data: bytes) -> tuple[bytes, list[Entry]]:
    """Повертає заголовок і тексти. Порядок важливий: програма звертається до текстів за номером."""
    if data[:4] != MAGIC:
        raise ValueError("це не файл мови")
    count = struct.unpack_from("<H", data, 4)[0]
    entries = []
    for i in range(count):
        at = HEADER_SIZE + ENTRY_SIZE * i
        offset, length, kind = struct.unpack_from("<IHB", data, at)
        entries.append(Entry(data[at + 7 : at + ENTRY_SIZE], kind, data[offset : offset + length]))
    return data[:HEADER_SIZE], entries


def build(header: bytes, entries: list[Entry]) -> bytes:
    """Збирає файл назад."""
    offset = HEADER_SIZE + ENTRY_SIZE * len(entries)
    table = b""
    for entry in entries:
        table += struct.pack("<IHB", offset, len(entry.text), entry.kind) + entry.name
        offset += len(entry.text)
    return header + table + b"".join(entry.text for entry in entries)

"""Образ оновлення (AOTA): заголовок, опис `ota.xml`, розділи й дані супутників у кінці.

    0x000   заголовок: "AOTA", сума, 0x0C кількість записів, 0x14 де починається хвіст
    0x200   записи по 32 байти: назва[16], зсув, розмір, 0, crc32
    0x400   ota.xml, за ним розділи з кроком 0x200

Розділи стиснуті шматками, кожен після 16 байтів: "LZMA", 16, стиснутий розмір, справжній розмір.
"""

import lzma
import struct
import zlib

from wp2apps import firmware

HEADER_SIZE = 0x400
TABLE = 0x200
RECORD = struct.Struct("<16sIIII")
STEP = 0x200
XML = "ota.xml"


class Container:
    def __init__(self, data: bytes):
        if data[:4] != b"AOTA" or len(data) < HEADER_SIZE:
            raise ValueError("це не образ оновлення")
        count, tail = struct.unpack_from("<I4xI", data, 0x0C)
        self.header = bytearray(data[:HEADER_SIZE])
        self.parts: dict[str, bytes] = {}
        for i in range(count):
            name, start, size, _, crc = RECORD.unpack_from(data, TABLE + i * RECORD.size)
            content = bytes(data[start : start + size])
            if zlib.crc32(content) != crc:
                raise ValueError(f"{name.rstrip(bytes(1)).decode()}: пошкоджений розділ")
            self.parts[name.rstrip(b"\0").decode()] = content
        self.xml = self.parts.pop(XML).decode()
        self.tail = bytes(data[tail:])

    def unpacked(self, name: str) -> bytes:
        """Розділ без стиснення."""
        data, at, out = self.parts[name], 0, bytearray()
        while at + 16 <= len(data):
            mark, head, packed, size = struct.unpack_from("<4sIII", data, at)
            piece = lzma.decompress(data[at + head : at + head + packed], format=lzma.FORMAT_XZ)
            if mark != b"LZMA" or len(piece) != size:
                raise ValueError(f"{name}: пошкоджений шматок {at:#x}")
            out += piece
            at += head + packed
        return bytes(out)

    def put(self, name: str, stored: bytes, **fields: int) -> None:
        """Замінює вже стиснутий розділ і його поля в `ota.xml`."""
        if name not in self.parts:
            raise ValueError(f"в образі немає {name}")
        self.parts[name] = stored
        self.xml = firmware.ota_xml_set(self.xml, name, file_size=len(stored), **fields)

    def pack(self) -> bytes:
        header, body = bytearray(self.header), bytearray()
        for i, (name, content) in enumerate({XML: self.xml.encode(), **self.parts}.items()):
            body += bytes(-len(body) % STEP)
            record = (name.encode(), HEADER_SIZE + len(body), len(content), 0, zlib.crc32(content))
            RECORD.pack_into(header, TABLE + i * RECORD.size, *record)
            body += content
        body += bytes(-len(body) % STEP)
        struct.pack_into("<I", header, 0x14, HEADER_SIZE + len(body))
        struct.pack_into("<I", header, 4, zlib.crc32(header[8:]))
        return firmware.fix_aota_crc(bytes(header + body) + self.tail)

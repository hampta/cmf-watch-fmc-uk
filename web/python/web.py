"""Вхід для worker.js."""

import json
from pathlib import Path

import image
import program
import typeface

ROOT = Path("/fw")


def family(files) -> typeface.Family | None:
    return typeface.Family({int(weight): bytes(data) for weight, data in files}) if files else None


def build(chosen: str, text, figures, replies: str, accent: str, sound: str, say) -> bytes:
    kit = ROOT / "kit"
    tools = image.Kit(
        program.Stub.read(kit), (kit / "emoji.rom").read_bytes(), (kit / "loader.wp2app").read_bytes()
    )
    text, figures = family(text), family(figures)
    fonts = typeface.Fonts(text, figures) if text or figures else None
    custom_replies = json.loads(replies) if replies else None
    default_accent = accent or None
    default_sound = sound or None
    stock = ROOT / "stock.bin"
    data = stock.read_bytes()
    stock.unlink()
    return image.build(
        data, tools, frozenset(json.loads(chosen)), fonts, say, custom_replies, default_accent, default_sound
    )

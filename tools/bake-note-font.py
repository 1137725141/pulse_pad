#!/usr/bin/env python3
"""Rebuild the 13 px note font from Ubuntu's Noto Sans Mono CJK SC face.

Development tool only. Cargo consumes the checked-in alpha masks.
"""
import struct
import sys
from pathlib import Path
from PIL import ImageFont
from fontTools.ttLib import TTFont

source = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"
face = TTFont(source, fontNumber=7)
assert face["name"].getDebugName(1) == "Noto Sans Mono CJK SC"
font = ImageFont.truetype(source, 13, index=7)
records = bytearray()
pixels = bytearray()
for code in sorted(face.getBestCmap()):
    if code < 32:
        continue
    char = chr(code)
    mask, (left, top) = font.getmask2(char, mode="L", anchor="ls")
    width, height = mask.size
    advance = round(font.getlength(char) * 64)
    records.extend(struct.pack("<IbbBBh", code, left, -(top + height), width, height, advance))
    pixels.extend(bytes(mask))

count = len(records) // 10
assert count < 65535
target = Path(__file__).resolve().parents[1] / "ui/assets/notes.a8"
target.write_bytes(struct.pack("<I", count) + records + pixels)
print(f"{count} glyphs, {target.stat().st_size:,} bytes")

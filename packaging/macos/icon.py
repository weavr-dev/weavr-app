#!/usr/bin/env python3
"""Draws the app's icon for macOS: the sign of assets/weavr.svg on a dark tile, as other apps there have one.

    python packaging/macos/icon.py assets/weavr.icns     (needs Pillow; run it when the sign changes)
"""
import io
import re
import struct
import sys

from PIL import Image, ImageDraw

# The tile Apple's template has: 824 of 1024 wide, with corners of 185.
WHOLE, TILE, CORNER = 1024, 824, 185
GROUND = "#12161C"
FINER = 4
# Which picture each kind holds: two kinds share a size where one is for screens with double density.
KINDS = {b"icp4": 16, b"icp5": 32, b"ic11": 32, b"ic12": 64, b"ic07": 128, b"ic13": 256, b"ic08": 256, b"ic14": 512, b"ic09": 512, b"ic10": 1024}


def corners(path):
    """The corners of a path that is made of straight lines only."""
    at, all_of_them = (0.0, 0.0), []
    for word, numbers in re.findall(r"([MLHVZ]?)([^MLHVZ]*)", path):
        values = [float(n) for n in re.findall(r"-?\d+(?:\.\d+)?", numbers)]
        if word in ("H", "V"):
            for value in values:
                at = (value, at[1]) if word == "H" else (at[0], value)
                all_of_them.append(at)
        else:
            for x, y in zip(values[::2], values[1::2]):
                at = (x, y)
                all_of_them.append(at)
    return all_of_them


def draw(svg):
    size = WHOLE * FINER
    picture = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    pen = ImageDraw.Draw(picture)
    edge = (WHOLE - TILE) / 2 * FINER
    pen.rounded_rectangle((edge, edge, size - edge, size - edge), CORNER * FINER, fill=GROUND)
    # The sign is drawn on 512; so it takes three quarters of the tile and stands in its middle.
    groups = [(colour, corners(path)) for colour, inside in re.findall(r'<g fill="(#\w+)">(.*?)</g>', svg, re.S)
              for path in re.findall(r' d="([^"]+)"', inside)]
    points = [point for _, group in groups for point in group]
    left, right = min(x for x, _ in points), max(x for x, _ in points)
    top, low = min(y for _, y in points), max(y for _, y in points)
    scale = TILE * 0.74 / (right - left) * FINER
    for colour, group in groups:
        pen.polygon([(size / 2 + (x - (left + right) / 2) * scale, size / 2 + (y - (top + low) / 2) * scale) for x, y in group], fill=colour)
    return picture


def main(out):
    big = draw(open("assets/weavr.svg", encoding="utf-8").read())
    parts = b""
    for kind, size in KINDS.items():
        png = io.BytesIO()
        big.resize((size, size), Image.LANCZOS).save(png, "PNG", optimize=True)
        parts += kind + struct.pack(">I", len(png.getvalue()) + 8) + png.getvalue()
    open(out, "wb").write(b"icns" + struct.pack(">I", len(parts) + 8) + parts)


main(sys.argv[1])

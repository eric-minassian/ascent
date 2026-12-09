"""Writes the Moon's colour map (web/public/textures/moon-4096.jpg) from NASA's CGI Moon Kit
(LRO Camera wide-angle mosaic with the poles filled), and prints the map's mean linear luminance,
which the renderer scales to the Moon's geometric albedo:

    python3 scripts/moon.py lroc_color_poles_4k.tif

Source: https://svs.gsfc.nasa.gov/4720 (NASA's Scientific Visualization Studio).
"""

import sys
from pathlib import Path

from PIL import Image

OUT = Path(__file__).resolve().parent.parent / "web/public/textures/moon-4096.jpg"


def linear(c):
    c /= 255
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def main(path):
    image = Image.open(path).convert("RGB")
    if image.size != (4096, 2048):
        image = image.resize((4096, 2048), Image.Resampling.LANCZOS)
    image.save(OUT, quality=88, optimize=True)
    # Mean luminance over the sphere: rows weighted by the cosine of their latitude.
    import math

    small = image.resize((512, 256), Image.Resampling.BOX)
    total = weight = 0.0
    for y in range(256):
        w = math.cos((y + 0.5) / 256 * math.pi - math.pi / 2)
        for x in range(512):
            r, g, b = small.getpixel((x, y))
            total += w * (0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b))
            weight += w
    print(f"{OUT}: {OUT.stat().st_size} bytes, mean linear luminance {total / weight:.4f}")


if __name__ == "__main__":
    main(sys.argv[1])

"""Writes where the Earth's surface is open water (web/public/textures/earth-water-<width>.png),
for the Sun's glint off the sea, from Natural Earth's 1:10m land and lake polygons:

    python3 scripts/watermask.py ne_10m_land.geojson ne_10m_lakes.geojson

From https://github.com/nvkelso/natural-earth-vector (geojson/). White is water; the image is
equirectangular like the day imagery, longitude −180° at the left edge and north at the top.
"""

import json
import sys
from pathlib import Path

from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "web/public/textures"
SCALE = 4  # Drawn this much larger, then averaged down for soft coastlines.


def rings(path):
    for feature in json.loads(Path(path).read_text())["features"]:
        geometry = feature["geometry"]
        polygons = geometry["coordinates"] if geometry["type"] == "MultiPolygon" else [geometry["coordinates"]]
        for polygon in polygons:
            yield polygon[0], polygon[1:]


def main(land, lakes):
    for width in (4096, 8192):
        w, h = width * SCALE, width * SCALE // 2

        def pixel(p):
            return ((p[0] + 180) / 360 * w, (90 - p[1]) / 180 * h)

        image = Image.new("L", (w, h), 255)
        draw = ImageDraw.Draw(image)
        for fill, source in ((0, land), (255, lakes)):
            for outer, holes in rings(source):
                draw.polygon([pixel(p) for p in outer], fill=fill)
                for hole in holes:
                    draw.polygon([pixel(p) for p in hole], fill=255 - fill)
        image = image.resize((width, width // 2), Image.Resampling.BOX)
        target = OUT / f"earth-water-{width}.png"
        image.save(target, optimize=True)
        print(f"{target}: {target.stat().st_size} bytes")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])

"""Writes the naked-eye stars for the sky (web/public/data/stars.bin) from the Yale Bright Star
Catalogue, 5th revised edition (Hoffleit & Warren 1991):

    python3 scripts/stars.py bsc5.dat.gz

Catalogue: http://tdc-www.harvard.edu/catalogs/bsc5.dat.gz (the fixed-width text of CDS V/50).
Each star is five little-endian float32s: the unit vector to it in the J2000 equatorial frame, moved
along its proper motion to 2025.0, its visual magnitude and its B−V colour index (NaN when the
catalogue has none).
"""

import gzip
import math
import struct
import sys
from pathlib import Path

EPOCH = 2025.0
OUT = Path(__file__).resolve().parent.parent / "web/public/data/stars.bin"


def field(line, a, b):
    """Columns a..b, 1-based and inclusive as the catalogue's byte-by-byte description gives them."""
    return line[a - 1 : b].strip()


def main(path):
    out = bytearray()
    count = 0
    with gzip.open(path, "rt", encoding="latin-1") as f:
        for line in f:
            line = line.rstrip("\n").ljust(197)
            if not field(line, 76, 77) or not field(line, 103, 107):
                continue  # Entries withdrawn from the catalogue have no position.
            ra = (int(field(line, 76, 77)) + int(field(line, 78, 79)) / 60 + float(field(line, 80, 83)) / 3600) * 15
            dec = int(field(line, 85, 86)) + int(field(line, 87, 88)) / 60 + int(field(line, 89, 90)) / 3600
            if field(line, 84, 84) == "-":
                dec = -dec
            years = EPOCH - 2000.0
            pm_ra = float(field(line, 149, 154) or 0)  # arcsec/yr of right ascension, times cos δ
            pm_dec = float(field(line, 155, 160) or 0)
            dec += pm_dec * years / 3600
            ra += pm_ra * years / 3600 / max(math.cos(math.radians(dec)), 1e-6)
            bv = field(line, 110, 114)
            a, d = math.radians(ra), math.radians(dec)
            out += struct.pack(
                "<5f",
                math.cos(d) * math.cos(a),
                math.cos(d) * math.sin(a),
                math.sin(d),
                float(field(line, 103, 107)),
                float(bv) if bv else math.nan,
            )
            count += 1
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_bytes(out)
    print(f"{count} stars to {OUT}")


if __name__ == "__main__":
    main(sys.argv[1])

"""Picks the radiosonde sounding nearest a launch, or a stage's landing on a later day, from an
IGRA2 station file and writes it as a mission's weather, with the dew point wherever the sonde
measured humidity (crates/sim/data/weather/<mission>.json, <mission>-landing.json).

    unzip -p USM00074794-data.txt.zip | python3 scripts/sounding.py 2025-11-13T20:55:01Z > out.json

Station files: https://www.ncei.noaa.gov/data/integrated-global-radiosonde-archive/access/
(data-y2d for this year, data-por for earlier). It takes the release nearest the time that
reached 25 km, within 12 hours; a second argument sets another height, km, for a time whose
nearest sondes burst early (the model fades a sounding into the standard atmosphere above its top).
"""

import datetime as dt
import json
import math
import sys

STATIONS = {
    "USM00074794": "Cape Canaveral",
    "USM00072210": "Tampa Bay",
    "USM00072393": "Vandenberg",
    "USM00072250": "Brownsville",
    "FGM00081405": "Cayenne",
    "JAM00047827": "Kagoshima",
    "NZM00093417": "Paraparaumu",
}
# Geopotential to geometric height, with the radius the US Standard Atmosphere uses.
R0 = 6_356_766.0
R_AIR = 287.053
G0 = 9.80665
MIN_TOP = 25_000.0
MAX_HOURS = 12.0
SPACING = 200.0


def release_time(header):
    year, month, day, hour = (int(header[a:b]) for a, b in ((13, 17), (18, 20), (21, 23), (24, 26)))
    nominal = dt.datetime(year, month, day, 0 if hour == 99 else hour, tzinfo=dt.UTC)
    rel = header[27:31]
    if not rel.strip() or rel[:2] == "99":
        return nominal
    minute = int(rel[2:]) if rel[2:] != "99" else 0
    released = nominal.replace(hour=int(rel[:2]), minute=minute)
    # The header's date is the nominal time's: a sonde sent up at 2315 for 00 UTC went the day before.
    if released - nominal > dt.timedelta(hours=12):
        released -= dt.timedelta(days=1)
    elif nominal - released > dt.timedelta(hours=12):
        released += dt.timedelta(days=1)
    return released


def field(line, a, b):
    v = line[a:b].strip()
    return None if v in ("", "-9999", "-8888") else int(v)


def soundings(lines):
    current = None
    for line in lines:
        if line.startswith("#"):
            if current:
                yield current
            current = {"station": line[1:12], "released": release_time(line), "rows": []}
        elif current:
            current["rows"].append(
                {
                    "p": field(line, 9, 15),
                    "z": field(line, 16, 21),
                    "t": field(line, 22, 27),
                    "rh": field(line, 28, 33),
                    "dpdp": field(line, 34, 39),
                    "dir": field(line, 40, 45),
                    "speed": field(line, 46, 51),
                }
            )
    if current:
        yield current


def thin(points):
    out = []
    for p in sorted(points):
        if not out or p[0] - out[-1][0] >= SPACING:
            out.append(p)
    return out


def geopotential(rows):
    """(geopotential height, K, Pa) for every level with a temperature and pressure. Most carry no
    height: the hypsometric equation climbs to them from the last level that does."""
    levels = sorted(
        ((r["p"], r["t"] / 10 + 273.15, r["z"]) for r in rows if r["p"] and r["t"] is not None),
        reverse=True,
    )
    out = []
    for p, t, z in levels:
        if z is None:
            if not out:
                continue
            p0, t0, z0 = out[-1][2], out[-1][1], out[-1][0]
            z = z0 + R_AIR / G0 * 0.5 * (t + t0) * math.log(p0 / p)
        out.append((float(z), t, float(p)))
    return out


def dewpoint(r):
    """Dew point, K, from the dewpoint depression or, without one, the relative humidity (over
    water, Magnus–Tetens with Alduchov & Eskridge's coefficients)."""
    t = r["t"] / 10
    if r["dpdp"] is not None:
        return t - r["dpdp"] / 10 + 273.15
    if r["rh"] is not None and r["rh"] > 0:
        a, b = 17.625, 243.04
        g = math.log(r["rh"] / 1000) + a * t / (b + t)
        return b * g / (a - g) + 273.15
    return None


def convert(snd):
    def geometric(h):
        return R0 * h / (R0 - h)

    thermo = thin([(geometric(h), t, p) for h, t, p in geopotential(snd["rows"])])
    # Wind levels without a height take one from their pressure, log-linear between levels.
    by_p = sorted(((math.log(p), z) for z, _, p in thermo), reverse=True)

    def height_at(p):
        lp = math.log(p)
        for (l0, z0), (l1, z1) in zip(by_p, by_p[1:]):
            if l1 <= lp <= l0:
                return z0 + (z1 - z0) * (lp - l0) / (l1 - l0)
        return None

    humidity = []
    for r in snd["rows"]:
        if not r["p"] or r["t"] is None:
            continue
        td = dewpoint(r)
        z = height_at(r["p"])
        if td is not None and z is not None:
            humidity.append((z, round(td, 2)))

    winds = []
    for r in snd["rows"]:
        if r["dir"] is None or r["speed"] is None:
            continue
        z = geometric(r["z"]) if r["z"] is not None else (height_at(r["p"]) if r["p"] else None)
        if z is None:
            continue
        speed, direction = r["speed"] / 10, math.radians(r["dir"])
        # Meteorological direction is where the wind blows from.
        winds.append((z, round(-speed * math.sin(direction), 2), round(-speed * math.cos(direction), 2)))
    return {
        "station": f"{STATIONS.get(snd['station'], snd['station'])} ({snd['station']})",
        "released": snd["released"].strftime("%Y-%m-%dT%H:%MZ"),
        "levels": [[round(z, 1), round(t, 2), round(p, 1)] for z, t, p in thermo],
        "winds": [[round(z, 1), u, v] for z, u, v in thin(winds)],
        "dewpoints": [[round(z, 1), td] for z, td in thin(humidity)],
    }


def main():
    when = dt.datetime.fromisoformat(sys.argv[1].replace("Z", "+00:00"))
    min_top = float(sys.argv[2]) * 1000 if len(sys.argv) > 2 else MIN_TOP
    best = None
    for snd in soundings(sys.stdin):
        hours = abs((snd["released"] - when).total_seconds()) / 3600
        if hours > MAX_HOURS:
            continue
        top = max((r["z"] for r in snd["rows"] if r["z"] is not None), default=0)
        if top < min_top:
            continue
        if best is None or hours < best[0]:
            best = (hours, snd)
    if best is None:
        sys.exit(f"no sounding reaching {min_top / 1000:.0f} km within {MAX_HOURS:.0f} h of {sys.argv[1]}")
    json.dump(convert(best[1]), sys.stdout, separators=(",", ":"))
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()

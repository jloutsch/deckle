# SPDX-License-Identifier: GPL-3.0-or-later
"""Run from repo root with a directory of Natural Earth public domain GeoJSON.
https://github.com/nvkelso/natural-earth-vector/tree/master/geojson
50m.json = ne_50m_land.geojson, rivers.json = ne_50m_rivers_lake_centerlines.geojson,
10m.json = ne_10m_populated_places_simple.geojson. No network at runtime.
"""
import json
import math
import sys
from pathlib import Path


def features(name):
    return json.loads((Path(sys.argv[1]) / (name + ".json")).read_text())["features"]


def path(line):
    points = []
    for lon, lat in line:
        lat = max(-85, min(85, lat))
        y = -math.degrees(math.asinh(math.tan(math.radians(lat))))
        point = f"{lon:.2f},{y:.2f}"
        if not points or point != points[-1]:
            points.append(point)
    return "M" + " ".join(points) if len(points) > 1 else ""


land = []
for f in features("50m"):
    g = f["geometry"]
    coords = g["coordinates"]
    for polygon in coords if g["type"] == "MultiPolygon" else [coords]:
        for ring in polygon:
            if len(ring) >= 12:
                land.append(path(ring) + "Z")
water = [path(line) for f in features("rivers") if f["properties"]["scalerank"] <= 4
         for line in f["geometry"]["coordinates"]]
Path("apps/desktop/src/serialLand.json").write_text(json.dumps({
    "land": "".join(land), "water": "".join(water)
}) + "\n")

# Prefer larger cities where names coincide. Supplement with period spellings,
# smaller ports and geographic landmarks (approximate centres).
places = {}
for p in sorted((f["properties"] for f in features("10m")), key=lambda p: p["pop_max"]):
    name = p["name"]
    if p["scalerank"] <= 4 or name in {"Varna", "Tobolsk", "Gibraltar", "Haarlem"} or (
        p["iso_a2"] == "GB" and name in {"Newcastle", "York", "Scarborough", "Exeter", "Dover", "Leeds", "Liverpool"}
    ):
        if len(name) >= 4 and name not in {
            "Mary", "George", "Orange", "Norfolk", "Same", "Guide", "Sale",
            "Young", "Providence", "Lincoln", "Derby", "Launceston", "Reading",
        }:
            places[name] = p["latitude"], p["longitude"]
places.update({
    "Whitby": (54.486, -0.615), "Bistritz": (47.134, 24.497),
    "Klausenburgh": (46.77, 23.59), "Buda-Pesth": (47.50, 19.04),
    "Borgo Pass": (47.24, 25.007), "Galatz": (45.435, 28.04),
    "Bosphorus": (41.12, 29.07), "Dardanelles": (40.20, 26.4),
    "Cape Matapan": (36.386, 22.48), "Sulina": (45.16, 29.65),
    "Durham": (54.776, -1.575), "Hull": (53.745, -0.336),
    "Harwich": (51.945, 1.29), "Newcastle": (54.976, -1.61),
})
Path("crates/deckle-digest/src/next/serial/places.tsv").write_text("".join(
    f"{name}\t{lat:.3f}\t{lon:.3f}\n" for name, (lat, lon) in sorted(places.items())
))

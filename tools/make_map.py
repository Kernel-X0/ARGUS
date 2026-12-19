#!/usr/bin/env python3
"""Builds ui/map.js (SVG paths of the 10 Cameroon regions + main cities) from geoBoundaries ADM1.
Source: geoBoundaries CMR ADM1 simplified (Wikimedia), CC BY 3.0. Usage: python3 tools/make_map.py"""
import json, math, os, urllib.request
here = os.path.dirname(os.path.abspath(__file__))
d = json.load(open(os.path.join(here, "cmr-adm1-geoBoundaries.geojson")))
names = {"Far North": "Extrême-Nord", "North": "Nord", "North-West": "Nord-Ouest", "East": "Est", "South": "Sud",
         "South-West": "Sud-Ouest", "West": "Ouest", "Centre": "Centre", "Adamaoua": "Adamaoua", "Littoral": "Littoral"}
CITIES = [("Yaoundé", 3.848, 11.502, 1), ("Douala", 4.051, 9.768, 0), ("Garoua", 9.301, 13.397, 0), ("Maroua", 10.591, 14.316, 0),
          ("Bamenda", 5.959, 10.146, 0), ("Bafoussam", 5.478, 10.418, 0), ("Ngaoundéré", 7.322, 13.584, 0), ("Bertoua", 4.577, 13.685, 0),
          ("Ebolowa", 2.900, 11.150, 0), ("Buea", 4.153, 9.243, 0)]

def dp(pts, eps):
    if len(pts) < 3: return pts
    (x1, y1), (x2, y2) = pts[0], pts[-1]; dx, dy = x2 - x1, y2 - y1; L = math.hypot(dx, dy) or 1e-12
    mi, md = 0, 0
    for i in range(1, len(pts) - 1):
        x, y = pts[i]; dist = abs(dy * (x - x1) - dx * (y - y1)) / L
        if dist > md: mi, md = i, dist
    if md > eps: return dp(pts[:mi + 1], eps)[:-1] + dp(pts[mi:], eps)
    return [pts[0], pts[-1]]

def simp(ring, eps):
    r = ring[:-1] if ring[0] == ring[-1] else ring
    j = max(range(len(r)), key=lambda i: (r[i][0] - r[0][0]) ** 2 + (r[i][1] - r[0][1]) ** 2)
    return dp(r[:j + 1], eps)[:-1] + dp(r[j:] + [r[0]], eps)[:-1]

allp = [p for f in d["features"] for r in f["geometry"]["coordinates"] for p in r]
lon0 = min(p[0] for p in allp); lon1 = max(p[0] for p in allp); lat0 = min(p[1] for p in allp); lat1 = max(p[1] for p in allp)
k = math.cos(math.radians((lat0 + lat1) / 2)); W = (lon1 - lon0) * k; H = lat1 - lat0; sc = 1000 / max(W, H)
pr = lambda p: ((p[0] - lon0) * k * sc, (lat1 - p[1]) * sc)
out = {}
for f in d["features"]:
    n = names[f["properties"]["shapeName"]]; g = f["geometry"]
    polys = g["coordinates"] if g["type"] == "MultiPolygon" else [g["coordinates"]]
    path = ""; A = 0; cx = cy = 0
    for poly in polys:
        q = [pr(p) for p in simp(poly[0], 0.018)]
        path += "M" + "L".join(f"{x:.0f} {y:.0f}" for x, y in q) + "Z"
        a = sx = sy = 0
        for i in range(len(q)):
            x0, y0 = q[i]; x1, y1 = q[(i + 1) % len(q)]; c = x0 * y1 - x1 * y0; a += c; sx += (x0 + x1) * c; sy += (y0 + y1) * c
        if a and abs(a) > abs(A): A = a; cx = sx / (3 * a); cy = sy / (3 * a)
    out[n] = {"d": path, "c": [round(cx), round(cy)]}
# Neighbouring countries (geoBoundaries ADM0, CC BY 3.0): context around the regions, drawn faintly.
NEIGH = [("NGA", "Nigeria", 8.6, 9.2), ("NER", "Niger", 9.8, 15.6), ("TCD", "Tchad", 18.2, 13.2), ("SDN", "Soudan", 24.8, 13.2), ("SSD", "Soudan du Sud", 28.0, 8.2),
         ("CAF", "Centrafrique", 20.6, 6.9), ("COD", "RD Congo", 22.5, 0.8), ("COG", "Congo", 15.3, 1.2), ("GAB", "Gabon", 11.9, -0.4), ("GNQ", "Guinée éq.", 10.6, 1.65),
         ("BEN", "Bénin", 2.3, 9.4)]
cache = os.path.join(here, "cache"); os.makedirs(cache, exist_ok=True)
def fetch(iso):
    f = os.path.join(cache, iso + ".geojson")
    if not os.path.exists(f):
        url = f"https://media.githubusercontent.com/media/wmgeolab/geoBoundaries/main/releaseData/gbOpen/{iso}/ADM0/geoBoundaries-{iso}-ADM0_simplified.geojson"
        req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
        open(f, "wb").write(urllib.request.urlopen(req, timeout=60).read())
    return json.load(open(f))
neigh = []; nlabels = []
for iso, name, lo, la in NEIGH:
    g = fetch(iso)["features"][0]["geometry"]
    polys = g["coordinates"] if g["type"] == "MultiPolygon" else [g["coordinates"]]
    path = ""
    for poly in polys:
        ring = poly[0]
        if not any(-3 < x < 30 and -9 < y < 21 for x, y in ring): continue
        q = [pr(p) for p in simp(ring, 0.07)]
        if len(q) < 4: continue
        path += "M" + "L".join(f"{x:.0f} {y:.0f}" for x, y in q) + "Z"
    neigh.append({"n": name, "d": path}); nlabels.append({"n": name, "x": round(pr((lo, la))[0]), "y": round(pr((lo, la))[1])})
cities = [{"n": n, "x": round(pr((lo, la))[0]), "y": round(pr((lo, la))[1]), "cap": bool(c)} for n, la, lo, c in CITIES]
js = "/* Limites des régions : geoBoundaries (Wikimedia), licence CC BY 3.0. Tracés simplifiés. */\nconst CMR = " + \
     json.dumps({"w": round(W * sc), "h": round(H * sc), "regions": out, "cities": cities, "neighbors": neigh, "nlabels": nlabels, "sea": {"n": "Golfe de Guinée", "x": round(pr((6.2, 1.6))[0]), "y": round(pr((6.2, 1.6))[1])}}, ensure_ascii=False, separators=(",", ":")) + ";\n"
open(os.path.join(here, "..", "ui", "map.js"), "w").write(js)
print(len(js), "octets")

"""Shared geography config for the open-data cutover (no geo libs needed).

`tunisia_polygon` is a coarse, hand-verified outline of Tunisia's territorial
extent, with vertices placed to:
  - include Tunis, Sfax, Sousse, Bizerte, Djerba, Le Kef, Tozeur, Cap Bon;
  - exclude eastern Algeria (Annaba/Tébessa/Constantine, lon <= 7.9), Italy
    (38.7N, 12.5E) and Libya (Tripoli 32.9N, 13.2E).

This replaces the old rectangle, which included eastern Algeria. It is a
geographic filter for OSM route centres, not a legal boundary: the source
OSM data is ODbL and no boundary claim is made here.

`PILOT_REGION` is the owner's suggested Greater Tunis box; verified against
the real export, it excludes Sfax and Cap Bon (south 36.60 < Cap Bon 36.45).
"""
from __future__ import annotations

# Ordered (lon, lat) around Tunisia's territorial outline.
# West edge starts just east of the Algerian towns in the bbox export (lon 7.9).
TUNISIA_POLYGON: tuple[tuple[float, float], ...] = (
    (8.20, 37.45),  # NW coast
    (8.20, 36.00),  # W  (Algerian bbox relations are lon <= 7.91)
    (7.95, 35.50),  # W  Redeyef / Gafsa region
    (7.85, 33.50),  # SW Tozeur / Nefta (Tébessa is lat 36.15, not in this band)
    (8.60, 31.40),  # S  near Tataouine
    (10.00, 31.20),  # S  southern tip
    (11.60, 32.80),  # SE
    (11.80, 35.00),  # E  coastal (Cap Bon/Nabeul/Chebba)
    (11.20, 36.20),  # E  Cap Bon
    (11.10, 36.90),  # NE coastal (Tébourba)
    (10.45, 37.10),  # NE Bizerte approaches
    (9.85, 37.55),  # N  Bizerte/Galite
    (9.00, 37.45),  # N  coast
)

# Owner's suggested Greater Tunis pilot region (south, west, north, east).
PILOT_REGION = (36.60, 9.95, 36.95, 10.45)


def point_in_polygon(lat, lon, ring=TUNISIA_POLYGON) -> bool:
    """Ray-casting; even-odd rule on a simple convex-ish outline."""
    if not isinstance(lat, (int, float)) or not isinstance(lon, (int, float)):
        return False
    inside = False
    n = len(ring)
    j = n - 1
    for i in range(n):
        yi, xi = ring[i][1], ring[i][0]
        yj, xj = ring[j][1], ring[j][0]
        if ((yi > lat) != (yj > lat)) and (lon < (xj - xi) * (lat - yi) / (yj - yi) + xi):
            inside = not inside
        j = i
    return inside


def in_tunisia(lat, lon) -> bool:
    return point_in_polygon(lat, lon)


def in_pilot_region(lat, lon) -> bool:
    s, w, n, e = PILOT_REGION
    return (isinstance(lat, (int, float)) and isinstance(lon, (int, float))
            and s <= lat <= n and w <= lon <= e)

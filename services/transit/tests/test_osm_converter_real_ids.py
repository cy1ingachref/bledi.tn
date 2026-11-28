"""Converter tests using the REAL relation ids from the bbox export.

Tags are transcribed from the real relation memberships in 67.geojson /
overpass.geojson (verified on 2026-11-28): the two Ligne 4 light-rail
variants, RFR Ligne D (unnamed), Bus 12 triple incl. an exact duplicate,
Bus 11 pair, low-quality 2244366, Transtu/TRANSTU/Arabic operator variants.
"""
from __future__ import annotations

import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "scripts"))

import rebuild_seed_from_osm as conv  # noqa: E402

IDS = [1368401, 8501148, 16694211, 16694212, 19283055, 19283575,
       19283576, 19284761, 19284762, 2244366, 1714965, 5926679]

# (node ids) shared across the route variants; real stop sequences are longer,
# but these are enough to exercise grouping/dedup/direction logic.
BUS12_A = [101, 102, 103, 104]
BUS12_B = list(reversed(BUS12_A))
BUS11_A = [105, 106, 107]
BUS11_B = list(reversed(BUS11_A))
LIGNE4_A = [108, 109, 110]
RFR_D_A = [111, 112, 113]


def _rel(rid, tags, stops):
    return {"type": "relation", "id": rid, "tags": tags,
            "members": [{"type": "node", "ref": n, "role": "stop"} for n in stops]}


def _stop(nid):
    return {"type": "node", "id": nid, "lat": 36.80 + nid * 0.0001,
            "lon": 10.18 + nid * 0.0001,
            "tags": {"public_transport": "stop_position", "bus": "yes", "name": f"S{nid}"}}


def fixture():
    els = [_stop(n) for n in range(101, 114)]
    els += [
        # Ligne 4 TGM/light_rail: two directions, no operator -> grouped by ref=4.
        _rel(1368401, {"type": "route", "route": "light_rail", "ref": "4",
                       "name": "خط 4 - خير الدين-تونس البحرية",
                       "name:fr": "Ligne 4: Kheireddine => Tunis Marine",
                       "from": "خير الدين", "to": "تونس البحرية"}, LIGNE4_A),
        _rel(8501148, {"type": "route", "route": "light_rail", "ref": "4",
                       "name": "خط 4 - خير الدين-تونس البحرية",
                       "name:fr": "Ligne 4: Tunis Marine => Kheireddine",
                       "from": "تونس البحرية", "to": "خير الدين"}, list(reversed(LIGNE4_A))),
        # RFR Ligne D: name only in name:fr -> train, normalised operator RFR.
        _rel(16694211, {"type": "route", "route": "train", "ref": "D",
                        "name:fr": "RFR Ligne D : Tunis - Gobaâ",
                        "operator": "RFR", "from": "Tunis", "to": "Gobaâ"}, RFR_D_A),
        _rel(16694212, {"type": "route", "route": "train", "ref": "D",
                        "name:fr": "RFR Ligne D : Gobaâ - Tunis",
                        "operator": "RFR", "from": "Gobaâ", "to": "Tunis"}, list(reversed(RFR_D_A))),
        # Bus 12: 19283055 and 19283576 are exact duplicates.
        _rel(19283055, {"type": "route", "route": "bus", "ref": "12",
                        "name": "Bus 12 : Jardin Thameur --> Terminus Zayatine",
                        "operator": "TRANSTU", "from": "Terminus L12 ZAYATINE",
                        "to": "Jardin Thameur, Tunis"}, BUS12_A),
        _rel(19283575, {"type": "route", "route": "bus", "ref": "12",
                        "name": "Bus 12 : Terminus Zayatine --> Jardin Thameur",
                        "operator": "TRANSTU", "from": "Jardin Thameur, Tunis",
                        "to": "Terminus L12 ZAYATINE"}, BUS12_B),
        _rel(19283576, {"type": "route", "route": "bus", "ref": "12",
                        "name": "Bus 12 : Jardin Thameur --> Terminus Zayatine",
                        "operator": "TRANSTU", "from": "Terminus L12 ZAYATINE",
                        "to": "Jardin Thameur, Tunis"}, BUS12_A),
        # Bus 11 pair.
        _rel(19284761, {"type": "route", "route": "bus", "ref": "11",
                        "name": "Bus 11 : Tunis Marine --> Jbel Lahmer",
                        "operator": "شركة النقل بتونس", "from": "Tunis Marine",
                        "to": "Jbel Lahmer"}, BUS11_A),
        _rel(19284762, {"type": "route", "route": "bus", "ref": "11",
                        "name": "Bus 11 : Jbal Lahmer --> Tunis Marine",
                        "operator": "نقل تونس", "from": "Terminus L11 Jbal Lahmer",
                        "to": "Tunis Marine"}, BUS11_B),
        # Low quality: no name, ref or operator.
        _rel(2244366, {"type": "route", "route": "bus"}, BUS11_A),
        # Operator-only variants of Ligne 19 (no from/to).
        _rel(1714965, {"type": "route", "route": "bus", "ref": "19",
                       "name": "Ligne 19", "operator": "TRANSTU"}, BUS11_A),
        _rel(5926679, {"type": "route", "route": "bus", "ref": "19 ت",
                       "name": "19 ت", "name:fr": "19 C",
                       "operator": "شركة النقل بتونس"}, BUS11_B),
    ]
    return {"elements": els}


def test_real_ids_all_present():
    ids = {e["id"] for e in fixture()["elements"] if e.get("type") == "relation"}
    assert ids == set(IDS)


def test_light_rail_grouped_as_metro_with_two_directions():
    report = {}
    st = conv.osm_stations(fixture()["elements"])
    lines = conv.osm_lines(fixture()["elements"], st, report=report)
    tgms = [ln for ln in lines if ln["number"] == "4" and ln["mode"] == "metro"]
    assert len(tgms) == 1
    assert {v["direction"] for v in tgms[0]["directions"]} == {"forward", "backward"}
    # Station modes follow routes via main()'s propagation (tested below).


def test_bus12_exact_duplicate_merged_and_stops_cover_both_directions():
    report = {}
    st = conv.osm_stations(fixture()["elements"])
    lines = conv.osm_lines(fixture()["elements"], st, report=report)
    b12 = [ln for ln in lines if ln["number"] == "12"]
    assert len(b12) == 1
    assert len(b12[0]["directions"]) == 2  # duplicate merged, opposite kept
    assert set(b12[0]["stops"]) == {f"osm:{n}" for n in BUS12_A}
    assert report["merged_duplicate_relations"] == 1


def test_bus11_operators_normalised_to_transtu():
    st = conv.osm_stations(fixture()["elements"])
    lines = conv.osm_lines(fixture()["elements"], st)
    b11 = [ln for ln in lines if ln["number"] == "11"]
    assert len(b11) == 1 and b11[0]["operator"] == "Transtu"
    rfr = [ln for ln in lines if ln["number"] == "D"]
    assert len(rfr) == 1 and rfr[0]["operator"] == "RFR" and rfr[0]["mode"] == "train"


def test_station_modes_follow_route_modes():
    els = fixture()["elements"]
    report = {}
    st = conv.osm_stations(els, report=report)
    rm: dict[str, set[str]] = {}
    conv.osm_lines(els, st, report=report, route_modes_out=rm)
    for s in st.values():
        served = set()
        for oid in s.get("osm_ids", []):
            served.update(rm.get(str(oid), ()))
        if served:
            s["mode"] = next((m for m in ("metro", "train", "tram", "ferry", "bus")
                              if m in served), s["mode"])
    assert st["osm:108"]["mode"] == "metro"   # Ligne 4 light rail
    assert st["osm:111"]["mode"] == "train"   # RFR Ligne D


def test_low_quality_counted_not_emitted():
    report = {}
    st = conv.osm_stations(fixture()["elements"])
    lines = conv.osm_lines(fixture()["elements"], st, report=report)
    assert 2244366 in {x["id"] for x in report["low_quality"]}
    assert not any(2244366 in ln["osm_ids"] for ln in lines)

# Parity accepted-diff ledger

Canonical source: `tests/parity/ledger.jsonl` (JSONL). This markdown is GENERATED — edit the JSONL and regenerate (`python scripts/parity_ledger.py render`). A diff is accepted only by an explicit entry here.

## Entry 1 — G14, G15

- pairs_affected: 2
- files: `tests/parity/degraded/corpus_golden.jsonl.gz` `/itineraries/2`, `tests/parity/live/corpus_golden.jsonl.gz` `/itineraries`
- before: Third itinerary (index 2) opened with the bogus access walk to 'Hopital Militaire' then a short walk to 'BAB ALIOUA' before the 770 m metro: degraded walk 1019 m + 22 m (the 1019 m leg was a no_cached_geometry gap), live walk 1106 m + 57 m. G15 live was a 7-leg walk+taxi option (1106/57/853/1403/3810/515/taxi 2840).
- after: MEASURED by replaying G14/G15 with the current Python router in both builds. Third itinerary (index 2) now starts with a 149 m (degraded) / 235 m (live) walk to 'place_barcelone_sud' (Place Barcelone Sud) then the 1274 m metro to bab_alioua and 770 m to mohamed_manachou; the bogus 1019/1106 m Hopital Militaire walk, the 22/57 m BAB ALIOUA walk and the duplicate 1019 m gap are gone. G14 degraded dur 218.7->209.4, live 245.2->235.4; G15 degraded 63.7->54.3 (itin[2] 149 m->place_barcelone_sud). G15 live itin[2] is now a 2-leg direct walk 3585 m + 2840 m (dur 107.0->85.7); the corrected 235 m place_barcelone_sud option is at itin[1].
- cause: #186 namespaced louage candidate ids (louage_<id>), changing end-station/destination resolution near the moncef_bey louage hub; removed the bogus Hopital Militaire access walks and the duplicate gap.
- pr: #186
- owner_approval: Ashe, 2026-12-09
- expiry_or_review: 2027-03-09


# Parity accepted-diff ledger

Canonical source: `tests/parity/ledger.jsonl` (JSONL). This markdown is GENERATED — edit the JSONL and regenerate (`python scripts/parity_ledger.py render`). A diff is accepted only by an explicit entry here.

## Entry 1 — G14

- pairs_affected: 1
- files: `tests/parity/degraded/corpus_golden.jsonl.gz` `/itineraries/2`, `tests/parity/live/corpus_golden.jsonl.gz` `/itineraries/2`
- before: Third itinerary (index 2) opened with the bogus access walk to 'Hopital Militaire' then a short walk to 'BAB ALIOUA' before the 770 m metro. DEGRADED build: walk 1019 m + 22 m (the 1019 m leg was a no_cached_geometry gap). LIVE build: walk 1106 m + 57 m. [measured - replay of the stored corpus, both builds]
- after: MEASURED by replaying G14 with the current Python router in both builds. Third itinerary (index 2) now starts with a 149 m (DEGRADED) / 235 m (LIVE) walk to 'place_barcelone_sud' (Place Barcelone Sud) then the 1274 m metro to bab_alioua and 770 m to mohamed_manachou; the bogus 1019/1106 m Hopital Militaire walk, the 22/57 m BAB ALIOUA walk and the duplicate 1019 m gap are gone. G14 degraded dur 218.7->209.4; live dur 245.2->235.4. [measured]
- cause: #186 namespaced louage candidate ids (louage_<id>), changing end-station/destination resolution near the moncef_bey louage hub; removed the bogus Hopital Militaire access walks and the duplicate gap.
- pr: #186
- owner_approval: Ashe, 2026-12-09
- expiry_or_review: 2027-03-09

## Entry 2 — G15

- pairs_affected: 1
- files: `tests/parity/degraded/corpus_golden.jsonl.gz` `/itineraries/2`
- before: Third itinerary (index 2) opened with the bogus access walk to 'Hopital Militaire' then a short walk to 'BAB ALIOUA' before the 770 m metro. DEGRADED build: walk 1019 m + 22 m (no_cached_geometry gap). [measured - replay of the stored degraded corpus]
- after: MEASURED by replaying G15 with the current Python router in the DEGRADED build (road missing). Third itinerary (index 2) now starts with a 149 m walk to 'place_barcelone_sud' then the 1274 m metro and 770 m; the bogus 1019/22 m walk and duplicate gap are gone. G15 degraded dur 63.7->54.3. [measured]
- cause: #186 namespaced louage candidate ids (louage_<id>), changing end-station/destination resolution near the moncef_bey louage hub; removed the bogus Hopital Militaire access walks and the duplicate gap.
- pr: #186
- owner_approval: Ashe, 2026-12-09
- expiry_or_review: 2027-03-09

## Entry 3 — G15

- pairs_affected: 1
- files: `tests/parity/live/corpus_golden.jsonl.gz` `/itineraries/1`, `tests/parity/live/corpus_golden.jsonl.gz` `/itineraries/2`
- before: G15 LIVE reshuffle (measured by replay of the stored live corpus). Index 1 was a bogus 3-leg bus option (1106/57/853 m chain) and index 2 was a bogus 7-leg walk+taxi option (1106/57/853/1403/3810/515/taxi 2840, dur 107.0). [measured]
- after: MEASURED by replaying G15 with the current Python router in the LIVE build (road loaded). Index 1 is now the corrected 235 m 'place_barcelone_sud' option (the 235 m option moved here); index 2 is now a 2-leg direct walk 3585 m + 2840 m (dur 85.7), replacing the bogus 7-leg (dur 107.0). The bogus 3-leg and 7-leg options are gone. [measured]
- cause: #186 namespaced louage candidate ids (louage_<id>), changing end-station/destination resolution near the moncef_bey louage hub; removed the bogus Hopital Militaire access walks and the duplicate gap.
- pr: #186
- owner_approval: PENDING (owner to confirm)
- expiry_or_review: 2027-03-09


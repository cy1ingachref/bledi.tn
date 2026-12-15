# Parity accepted-diff ledger

Canonical source: `tests/parity/ledger.jsonl` (JSONL). This markdown is GENERATED — edit the JSONL and regenerate (`python scripts/parity_ledger.py render`). A diff is accepted only by an explicit entry here.

## Entry 1 — G14

- pairs_affected: 1
- files (pointer -> accepted sha256 of replayed value): `tests/parity/degraded/corpus_golden.jsonl.gz` -> `/itineraries/2`@sha:5542a21f2058...; `tests/parity/live/corpus_golden.jsonl.gz` -> `/itineraries/2`@sha:456cd055bb09...
- before: Third itinerary (index 2) opened with the bogus access walk to 'Hopital Militaire' then a short walk to 'BAB ALIOUA' before the 770 m metro. DEGRADED build: walk 1019 m + 22 m (the 1019 m leg was a no_cached_geometry gap). LIVE build: walk 1106 m + 57 m. [measured - replay of the stored corpus, both builds]
- after: MEASURED by replaying G14 with the current Python router in both builds. Third itinerary (index 2) now starts with a 149 m (DEGRADED) / 235 m (LIVE) walk to 'place_barcelone_sud' (Place Barcelone Sud) then the 1274 m metro to bab_alioua and 770 m to mohamed_manachou; the bogus 1019/1106 m Hopital Militaire walk, the 22/57 m BAB ALIOUA walk and the duplicate 1019 m gap are gone. G14 degraded dur 218.7->209.4; live dur 245.2->235.4. [measured]
- cause: #186 namespaced louage candidate ids (louage_<id>), changing end-station/destination resolution near the moncef_bey louage hub; removed the bogus Hopital Militaire access walks and the duplicate gap.
- pr: #186
- owner_approval: Ashe, 2026-12-09
- expiry_or_review: 2027-03-09

## Entry 2 — G15

- pairs_affected: 1
- files (pointer -> accepted sha256 of replayed value): `tests/parity/degraded/corpus_golden.jsonl.gz` -> `/itineraries/2`@sha:fd696791641e...
- before: Third itinerary (index 2) opened with the bogus access walk to 'Hopital Militaire' then a short walk to 'BAB ALIOUA' before the 770 m metro. DEGRADED build: walk 1019 m + 22 m (no_cached_geometry gap). [measured - replay of the stored degraded corpus]
- after: MEASURED by replaying G15 with the current Python router in the DEGRADED build (road missing). Third itinerary (index 2) now starts with a 149 m walk to 'place_barcelone_sud' then the 1274 m metro and 770 m; the bogus 1019/22 m walk and duplicate gap are gone. G15 degraded dur 63.7->54.3. [measured]
- cause: #186 namespaced louage candidate ids (louage_<id>), changing end-station/destination resolution near the moncef_bey louage hub; removed the bogus Hopital Militaire access walks and the duplicate gap.
- pr: #186
- owner_approval: Ashe, 2026-12-09
- expiry_or_review: 2027-03-09

## Entry 3 — G15

- pairs_affected: 1
- files (pointer -> accepted sha256 of replayed value): `tests/parity/live/corpus_golden.jsonl.gz` -> `/itineraries/1`@sha:da1a9c5d063f..., `/itineraries/2`@sha:390554c1dd5a...
- before: G15 LIVE reshuffle (measured by replay of the stored live corpus). Index 1 is a 12-leg option: access walk 1106 m + walk 57 m + nine metro legs (770/2105/905/1090/695/1171/661/1845/889) + access walk 2678 m -- NOT a 3-leg bus option (there is no 853 m leg; that 853 m belongs to index 2). Index 2 is a 7-leg walk+taxi option: walk 1106 + walk 57 + walk 853 + walk 1403 + walk 3810 + walk 515 + taxi 2840 (dur 107.0); the 2840 m leg is taxi (type 'taxi'). [measured]
- after: MEASURED by replaying G15 with the current Python router in the LIVE build (road loaded). Index 1 is now a 12-leg option: access walk 235 m + metro 1274 m + nine metro legs (770/2105/905/1090/695/1171/661/1845/889) + access walk 2678 m. Index 2 is now a 2-leg walk: walk 3585 m + walk 2840 m (dur 85.7), replacing the 7-leg (dur 107.0); the 2840 m leg is now walk (type 'walk'), not taxi. The bogus 7-leg walk+taxi and the mislabelled 3-leg are gone. [measured]
- cause: #186 namespaced louage candidate ids (louage_<id>), changing end-station/destination resolution near the moncef_bey louage hub; removed the bogus Hopital Militaire access walks and the duplicate gap.
- pr: #186
- owner_approval: PENDING (owner to confirm)
- expiry_or_review: 2027-03-09


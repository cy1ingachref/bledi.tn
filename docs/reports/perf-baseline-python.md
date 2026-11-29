# Python transit API — R0 performance baseline

Measured 2026-11-29 on the owner's Windows host, base URL
`http://127.0.0.1:8011` (a **fresh** local uvicorn process, started for this
measurement) and `http://127.0.0.1:8000` inside the running `bleditn-transit-1`
container. All numbers are real outputs of `scripts/bench_api.py`; none are
copied from the port plan except where explicitly labelled.

## Machine and environment

- OS: Windows 10 (MSYS/git-bash shell), Python 3.11.15.
- CPU/RAM: not collected by the script; the host is the owner's development
  machine. RSS of the fresh local process was read with PowerShell
  `Get-Process -Id <pid>.WorkingSet64` = **885,129,216 bytes ≈ 844 MiB**.
- Service: `uvicorn bledi_transit.main:create_app --factory --host 127.0.0.1
  --port 8011 --log-level warning`, `PYTHONPATH=src`, `NOMINATIM_CONTACT` set
  from the environment (value not recorded here).
- Startup log from that process:
  `loaded seed: 7452 stations, 379 lines, 18 louage stops`;
  `road routing: graph road_graph.npz loaded in 3.6s (6308873 nodes,
  13086148 edges)`; `rail geometry: rail_graph.npz loaded in 0.0s`.
  A full process-ready timing was attempted but the second concurrent instance
  did not become healthy on this host, so **full startup-to-ready is NOT
  re-measured here**; the port plan's 3-4 s remains the documented figure.
- Percentiles: nearest-rank over 5 warm samples per endpoint.

## Exact commands

```bash
# fresh service (background process, then benchmark against it)
cd ~/bledi.tn/services/transit
PYTHONPATH=src NOMINATIM_CONTACT=<set-in-env> python -m uvicorn \
  bledi_transit.main:create_app --factory --host 127.0.0.1 --port 8011 --log-level warning

cd ~/bledi.tn
python scripts/bench_api.py --base-url http://127.0.0.1:8011 --warm-n 5 \
  --group golden   # plus the explicit query list below
```

The cold/warm table below was produced by importing `bench_api.bench()` with a
carefully chosen request list (the first call to each query on the fresh
process is genuinely cold):

```python
reqs = [r for r in all_requests() if r[1] in (
    'G01', 'M01_short_tunis_ariana', 'M02_medium_tunis_sousse',
    'M03_cross_tunis_gabes', 'M04_cross_train_rail',
    'M05_medium_bus_no_route', 'C01_health')]
res = bench('http://127.0.0.1:8011', warm_n=5, requests=reqs)
```

Raw output: `tests/parity/perf-cold-warm.json` (committed).
A second full 93-request benchmark against the already-warm container is in
`tests/parity/perf-raw.json` (committed, labelled **warm container** — its
"cold" column reflects a warm process and must not be read as cold latency).

## Cold and warm latency (fresh local process, seconds)

| Query | cold | warm p50 | warm p90 | warm p99 |
|---|---:|---:|---:|---:|
| G01 golden (metro TGM) | 17.576 | 0.389 | 0.410 | 0.410 |
| M01 short Tunis–Ariana | 7.926 | 0.349 | 0.398 | 0.398 |
| M02 medium Tunis–Sousse | 3.280 | 0.502 | 0.525 | 0.525 |
| M03 cross Tunis–Gabes | 10.685 | 0.521 | 0.555 | 0.555 |
| M04 cross, train+rail | 1.117 | 0.175 | 0.190 | 0.190 |
| M05 medium, bus only (no itinerary) | 0.321 | 0.319 | 0.326 | 0.326 |
| C01 `/health` | 0.012 | 0.013 | 0.015 | 0.015 |

Warm route-plan p50 is **0.349-0.521 s**, consistent with the port plan's
"about 0.5 s". Cold latencies here are higher than the port plan's 2.3-5.8 s
because this fresh process had an empty memo cache and the host was also
running the full Docker stack; treat these as this-host measurements, not a
replacement for the earlier ones.

## Warm container, whole 93-request corpus (seconds)

Full per-endpoint table: `tests/parity/perf-raw.json`. Selected rows:

| Endpoint | "cold" (warm process) | warm p50 | warm p90 | warm p99 |
|---|---:|---:|---:|---:|
| G01 golden | 0.190 | 0.190 | 0.193 | 0.193 |
| C09 `/map/roads` | 0.001 | 0.001 | 0.001 | 0.001 |
| C01 `/health` | 0.030 | 0.030 | 0.030 | 0.030 |

These numbers are from a container that had already served the parity corpus:
memo caches were populated. They are included only to show the steady-state
floor; the fresh-process table above is the cold baseline.

## Interpretation for R0

- Warm route-plan p90 on this host: **0.555 s** (cross), versus the proposed
  Rust target <= 50 ms — roughly 11x headroom.
- Cold route-plan on this host: **3.3-17.6 s**, versus the proposed Rust target
  <= 800 ms (ported A*) or <= 100 ms (precomputed geometry).
- The road-graph load alone measured **3.6 s** here, versus the proposed
  <= 1 s startup target.
- RSS ≈ **844 MiB**, versus the proposed <= 350 MB target (graph ~530 MB
  uncompressed).

Targets are **proposed**, recorded in `docs/decisions/0004-rust-migration.md`;
the owner may change them.

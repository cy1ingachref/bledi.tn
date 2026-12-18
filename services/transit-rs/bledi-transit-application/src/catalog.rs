//! Read-only catalog queries over the network: stops, lines, cities, track and
//! search. Ported from Python `application/catalog.py`.
//!
//! The port works on the raw seed `Value`s so every echoed field keeps its
//! source shape and order. Response construction follows the Python dict
//! literals key for key; numbers that Python passes through `round()` become
//! integers here (`round_dec` keeps banker's rounding).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use serde_json::{json, Map, Value};

use bledi_transit_domain::cities::{nearest_city, CITY_SEATS};
use bledi_transit_domain::fares::round_dec;
use bledi_transit_domain::geo::{haversine_m, simplify};
use bledi_transit_domain::modes::{canonical_mode, label_fr, USER_MODES};
use bledi_transit_domain::places::PLACES;
use bledi_transit_domain::stations::{primary_station_mode, station_modes, UNCLASSIFIED};
use bledi_transit_domain::textnorm::{core_tokens, fold, pretty};
use bledi_transit_domain::tunables::GEOMETRY_REQUIRED_M;
use bledi_transit_graph::catalog_data::{
    line_stops, truthy, CatalogData, LOUAGE_LINKS_FILE, MAP_RAIL_FILE, MAP_ROADS_FILE,
    OVERPASS_FILE,
};
use bledi_transit_graph::rail_graph::RailGraph;
use bledi_transit_graph::road_graph::RoadGraph;

/// Python `AppError` codes the catalog raises.
#[derive(Debug, Clone)]
pub enum CatalogError {
    NotFound(String),
    InvalidRequest(String),
    Unavailable(String),
}

impl CatalogError {
    pub fn detail(&self) -> &str {
        match self {
            Self::NotFound(d) | Self::InvalidRequest(d) | Self::Unavailable(d) => d,
        }
    }
}

pub struct Catalog {
    pub data: CatalogData,
    rail: Option<Arc<RailGraph>>,
    road: Option<Arc<RoadGraph>>,
    station_by_id: HashMap<String, usize>,
    line_by_id: HashMap<String, usize>,
    lines_by_number: HashMap<String, Vec<usize>>,
    lines_by_station: HashMap<String, Vec<String>>,
    louage_routes_by_stop: HashMap<String, Vec<usize>>,
}

impl Catalog {
    pub fn station_count(&self) -> usize {
        self.data.stations.len()
    }

    pub fn line_count(&self) -> usize {
        self.data.lines.len()
    }

    pub fn new(data: CatalogData) -> Self {
        Self::with_geometry(data, None, None)
    }

    /// Catalog with the live rail track graph for line-detail stitching.
    pub fn with_rail(data: CatalogData, rail: Option<Arc<RailGraph>>) -> Self {
        Self::with_geometry(data, rail, None)
    }

    /// Catalog with both live geometry graphs for line-detail stitching.
    pub fn with_geometry(
        data: CatalogData,
        rail: Option<Arc<RailGraph>>,
        road: Option<Arc<RoadGraph>>,
    ) -> Self {
        let mut station_by_id = HashMap::new();
        for (i, st) in data.stations.iter().enumerate() {
            if let Some(id) = st.get("id").and_then(Value::as_str) {
                station_by_id.insert(id.to_string(), i);
            }
        }

        let mut line_by_id = HashMap::new();
        let mut lines_by_number: HashMap<String, Vec<usize>> = HashMap::new();
        let mut lines_by_station: HashMap<String, Vec<String>> = HashMap::new();
        for (i, ln) in data.lines.iter().enumerate() {
            let id = ln.get("id").and_then(Value::as_str).unwrap_or("");
            if !id.is_empty() {
                line_by_id.insert(id.to_string(), i);
            }
            let number = match ln.get("number") {
                Some(v) if truthy(Some(v)) => py_str(v),
                _ => match ln.get("route_id") {
                    Some(v) if truthy(Some(v)) => py_str(v),
                    _ => String::new(),
                },
            };
            if !number.is_empty() {
                lines_by_number.entry(number).or_default().push(i);
            }
            if !id.is_empty() {
                for sid in line_stops(ln) {
                    if let Value::String(sid) = sid {
                        lines_by_station
                            .entry(sid.clone())
                            .or_default()
                            .push(id.to_string());
                    }
                }
            }
        }

        let mut louage_routes_by_stop: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, r) in data.louage_routes.iter().enumerate() {
            for key in ["from", "to"] {
                if let Some(Value::String(endpoint)) = r.get(key) {
                    louage_routes_by_stop
                        .entry(endpoint.clone())
                        .or_default()
                        .push(i);
                }
            }
        }

        Self {
            data,
            rail,
            road,
            station_by_id,
            line_by_id,
            lines_by_number,
            lines_by_station,
            louage_routes_by_stop,
        }
    }

    fn station(&self, id: &str) -> Option<&Value> {
        self.station_by_id.get(id).map(|&i| &self.data.stations[i])
    }

    fn line(&self, id: &str) -> Option<&Value> {
        self.line_by_id.get(id).map(|&i| &self.data.lines[i])
    }

    /// Every stop as a GeoJSON feature, louage hubs appended after the transit
    /// stops. Python `Catalog.stations`.
    pub fn stations(&self) -> Value {
        let mut features: Vec<Value> = Vec::new();
        for s in &self.data.stations {
            let (lat, lon) = match (s.get("lat"), s.get("lon")) {
                (Some(lat), Some(lon)) if truthy(Some(lat)) && truthy(Some(lon)) => (
                    lat.as_f64().unwrap_or_default(),
                    lon.as_f64().unwrap_or_default(),
                ),
                _ => continue,
            };
            let (primary, extras) = station_mode_inputs(s);
            features.push(json!({
                "geometry": {"type": "Point", "coordinates": [lon, lat]},
                "properties": {
                    "id": s.get("id"),
                    "name": s.get("name"),
                    "name_en": s.get("name_en"),
                    "mode": primary_station_mode(&primary, &extras),
                    "modes": station_modes(&primary, &extras),
                    "mode_raw": s.get("mode"),
                    "operator": s.get("operator"),
                    "route_type": s.get("route_type"),
                    "license_status": s.get("license_status"),
                    "city": nearest_city(lat, lon),
                    "source": s.get("source"),
                    "lines": s.get("lines_served").cloned().unwrap_or_else(empty_array),
                },
            }));
        }

        for s in &self.data.louage_stations {
            let loc = s.get("location");
            let (lat, lon) = match (
                loc.and_then(|l| l.get("lat")),
                loc.and_then(|l| l.get("lon")),
            ) {
                (Some(lat), Some(lon)) if truthy(Some(lat)) && truthy(Some(lon)) => (
                    lat.as_f64().unwrap_or_default(),
                    lon.as_f64().unwrap_or_default(),
                ),
                _ => continue,
            };
            let id = s.get("id").and_then(Value::as_str).unwrap_or("");
            let routes: Vec<&Value> = self
                .louage_routes_by_stop
                .get(id)
                .map(|idx| idx.iter().map(|&i| &self.data.louage_routes[i]).collect())
                .unwrap_or_default();
            let raw_modes: BTreeSet<String> = routes
                .iter()
                .filter_map(|r| r.get("mode"))
                .filter(|m| truthy(Some(m)))
                .map(py_str)
                .collect();
            let mode_raw = if raw_modes.len() == 1 {
                Value::String(raw_modes.iter().next().cloned().unwrap_or_default())
            } else {
                Value::String("louage".into())
            };
            let name = or_value(&[s.get("name_fr"), s.get("name_en"), s.get("id")]);
            let city = match s.get("governorate") {
                Some(g) if truthy(Some(g)) => g.clone(),
                _ => Value::String(nearest_city(lat, lon).to_string()),
            };
            let lines: Vec<Value> = routes
                .iter()
                .map(|r| {
                    json!({
                        "route_short_name": r.get("mode").cloned().unwrap_or(Value::Null),
                        "route_color": Value::Null,
                        "direction": format!("{} → {}", py_str_of(r.get("from")), py_str_of(r.get("to"))),
                        "route_id": r.get("from").cloned().unwrap_or(Value::Null),
                    })
                })
                .collect();
            features.push(json!({
                "geometry": {"type": "Point", "coordinates": [lon, lat]},
                "properties": {
                    "id": format!("louage_{id}"),
                    "name": name,
                    "name_en": s.get("name_en"),
                    "mode": "louaj",
                    "modes": ["louaj"],
                    "mode_raw": mode_raw,
                    "operator": "Louage",
                    "route_type": s.get("type"),
                    "license_status": "unknown-third-party",
                    "city": city,
                    "source": "louage",
                    "fare_display": s.get("fare_display"),
                    "lines": lines,
                },
            }));
        }

        let mut by_mode: Vec<(String, i64)> = Vec::new();
        for f in &features {
            let props = &f["properties"];
            let fallback = vec![props.get("mode").cloned().unwrap_or(Value::Null)];
            let modes = match props.get("modes").and_then(Value::as_array) {
                Some(list) if !list.is_empty() => list.clone(),
                _ => fallback,
            };
            for m in modes {
                if truthy(Some(&m)) {
                    bump(&mut by_mode, &py_str(&m));
                }
            }
        }

        json!({
            "features": features,
            "metadata": {
                "count": features.len(),
                "total": self.data.stations.len(),
                "by_mode": by_count(by_mode),
            },
        })
    }

    /// Physical track per stop pair, or `None` when route geometry was never
    /// built. Python `Catalog.track`.
    pub fn track(
        &self,
        modes: Option<&str>,
        bbox: Option<&str>,
        simplify: f64,
    ) -> Result<Option<Value>, CatalogError> {
        let mut wanted: Option<HashSet<&'static str>> = None;
        if let Some(raw) = modes {
            let set: HashSet<&'static str> = raw
                .split(',')
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .map(|m| canonical_mode(&m.to_lowercase()))
                .collect();
            if !set.is_empty() {
                wanted = Some(set);
            }
        }

        let mut box_: Option<(f64, f64, f64, f64)> = None;
        if let Some(raw) = bbox {
            let parts: Vec<&str> = raw.split(',').collect();
            if parts.len() != 4 {
                return Err(CatalogError::InvalidRequest(
                    "bbox must be min_lon,min_lat,max_lon,max_lat".into(),
                ));
            }
            let parsed: Result<Vec<f64>, _> = parts.iter().map(|p| p.parse::<f64>()).collect();
            let nums = parsed
                .map_err(|_| CatalogError::InvalidRequest("bbox values must be numbers".into()))?;
            box_ = Some((nums[0], nums[1], nums[2], nums[3]));
        }

        let Some(segments) = &self.data.segments else {
            return Ok(None);
        };

        let in_box = |la: f64, lo: f64| match box_ {
            None => true,
            Some((min_lon, min_lat, max_lon, max_lat)) => {
                min_lat <= la && la <= max_lat && min_lon <= lo && lo <= max_lon
            }
        };

        let mut out: Vec<Value> = Vec::new();
        let mut by_mode: Vec<(String, i64)> = Vec::new();
        let mut missing = 0i64;
        for (key, seg) in segments {
            let seg_mode = canonical_mode(&py_str_of(seg.get("mode")));
            if wanted.as_ref().is_some_and(|w| !w.contains(seg_mode)) {
                continue;
            }
            let source = seg.get("source").cloned().unwrap_or(Value::Null);
            let points: &[Value] = seg
                .get("geometry")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let simplified: Option<Vec<Value>> = if simplify > 0.0 && points.len() > 2 {
                Some(simplify_points(points, simplify))
            } else {
                None
            };
            let pts: &[Value] = simplified.as_deref().unwrap_or(points);
            if pts.len() < 2 {
                let (a, b) = match key.split_once('|') {
                    Some((a, b)) => (a, b),
                    None => (key.as_str(), ""),
                };
                let pa = self.station(a);
                let pb = self.station(b);
                let (Some(pa), Some(pb)) = (pa, pb) else {
                    continue;
                };
                let (pa_lat, pb_lat) = (pa.get("lat"), pb.get("lat"));
                if !truthy(pa_lat) || !truthy(pb_lat) {
                    continue;
                }
                let (pa_lat, pa_lon) = (num(pa_lat), num(pa.get("lon")));
                let (pb_lat, pb_lon) = (num(pb_lat), num(pb.get("lon")));
                let (Some(pa_lat), Some(pa_lon), Some(pb_lat), Some(pb_lon)) =
                    (pa_lat, pa_lon, pb_lat, pb_lon)
                else {
                    continue;
                };
                if !(in_box(pa_lat, pa_lon) || in_box(pb_lat, pb_lon)) {
                    continue;
                }
                missing += 1;
                out.push(json!({
                    "id": key,
                    "mode": seg_mode,
                    "source": source,
                    "has_geometry": false,
                    "geometry": [],
                    "from_stop_id": a,
                    "to_stop_id": b,
                    "straight_m": round_int(haversine_m(pa_lat, pa_lon, pb_lat, pb_lon)),
                }));
                continue;
            }
            let inside = pts.iter().any(|p| match point(p) {
                Some((la, lo)) => in_box(la, lo),
                None => false,
            });
            if !inside {
                continue;
            }
            bump(&mut by_mode, seg_mode);
            out.push(json!({
                "id": key,
                "mode": seg_mode,
                "source": source,
                "has_geometry": true,
                "geometry": simplified.unwrap_or_else(|| points.to_vec()),
            }));
        }

        let available_modes: Vec<String> = {
            let mut keys: Vec<String> = by_mode.iter().map(|(m, _)| m.clone()).collect();
            keys.sort();
            keys
        };
        Ok(Some(json!({
            "segments": out,
            "metadata": {
                "count": out.len(),
                "by_mode": by_count(by_mode),
                "missing_geometry": missing,
                "available_modes": available_modes,
            },
        })))
    }

    /// LineString features of a prebuilt overlay, converted to [lat, lon].
    pub fn map_layer(&self, name: &str, kind: &str) -> Result<Value, CatalogError> {
        let (file, data) = match name {
            "rail" => (MAP_RAIL_FILE, self.data.rail_layer.as_ref()),
            "roads" => (MAP_ROADS_FILE, self.data.roads_layer.as_ref()),
            _ => (name, None),
        };
        let data = data.ok_or_else(|| {
            CatalogError::Unavailable(format!(
                "{file} is missing; run `python tool/build_map_overlays.py` to build it from Downloads/tunisia-transport-data"
            ))
        })?;
        let mut feats: Vec<Value> = Vec::new();
        if let Some(features) = data.get("features").and_then(Value::as_array) {
            for f in features {
                let geom = f.get("geometry");
                if geom.and_then(|g| g.get("type")).and_then(Value::as_str) != Some("LineString") {
                    continue;
                }
                let coords = geom
                    .and_then(|g| g.get("coordinates"))
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                if coords.len() < 2 {
                    continue;
                }
                let converted: Vec<Value> = coords
                    .iter()
                    .map(|c| match c.as_array() {
                        Some(pair) if pair.len() >= 2 => {
                            json!([pair.get(1).cloned().unwrap_or(Value::Null), pair[0].clone()])
                        }
                        _ => Value::Null,
                    })
                    .collect();
                feats.push(json!({
                    "kind": kind,
                    "properties": f.get("properties").cloned().unwrap_or_else(empty_object),
                    "geometry": converted,
                }));
            }
        }
        let mut metadata = match data.get("metadata") {
            Some(Value::Object(map)) => map.clone(),
            _ => Map::new(),
        };
        metadata.insert("returned".into(), json!(feats.len()));
        Ok(json!({ "features": feats, "metadata": metadata }))
    }

    /// Places each national louage station serves. Python returns the file.
    pub fn louage_links(&self) -> Result<Value, CatalogError> {
        self.data.louage_links.clone().ok_or_else(|| {
            CatalogError::Unavailable(format!(
                "{LOUAGE_LINKS_FILE} is missing; run `python tool/build_station_index.py`"
            ))
        })
    }

    /// Rider guide + other-modes encyclopedia, verbatim from the data file.
    pub fn encyclopedia(&self) -> Value {
        match &self.data.encyclopedia {
            Some(v) => v.clone(),
            None => json!({
                "error": "encyclopedia not generated",
                "generated_by": "scripts/build_encyclopedia.py",
            }),
        }
    }

    /// Taxi/louage/bus stations from the local Overpass export as GeoJSON.
    pub fn overpass_taxi_louage(&self) -> Value {
        let Some(obj) = &self.data.overpass else {
            return json!({"type": "FeatureCollection", "features": []});
        };
        let mut features: Vec<Value> = Vec::new();
        for s in obj
            .get("stations")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let (Some(lat), Some(lon)) = (s.get("lat"), s.get("lon")) else {
                continue;
            };
            if !truthy(Some(lat)) || !truthy(Some(lon)) {
                continue;
            }
            let name = or_value(&[
                s.get("name"),
                s.get("name_ar"),
                s.get("name_fr"),
                s.get("name_en"),
            ]);
            let name = if truthy(Some(&name)) {
                name
            } else {
                Value::String(String::new())
            };
            let route_type = match s.get("louage_route_type") {
                Some(v) if truthy(Some(v)) => v.clone(),
                _ => Value::String("local".into()),
            };
            features.push(json!({
                "type": "Feature",
                "properties": {
                    "id": s.get("id"),
                    "name": name,
                    "mode": "taxi_louage",
                    "operator": "",
                    "type": "station",
                    "louage_route_type": route_type,
                },
                "geometry": {"type": "Point", "coordinates": [lon, lat]},
            }));
        }
        let _ = OVERPASS_FILE;
        json!({"type": "FeatureCollection", "features": features})
    }

    /// Governorates with per-mode stop counts, largest first.
    pub fn cities(&self) -> Value {
        let mut order: Vec<String> = Vec::new();
        let mut centres: HashMap<String, [f64; 3]> = HashMap::new();
        let mut counts: HashMap<String, Vec<(String, i64)>> = HashMap::new();

        let mut bucket = |city: String, mode: String, lat: f64, lon: f64| {
            if !centres.contains_key(&city) {
                order.push(city.clone());
                centres.insert(city.clone(), [0.0, 0.0, 0.0]);
            }
            let entry = counts.entry(city.clone()).or_default();
            match entry.iter_mut().find(|(m, _)| *m == mode) {
                Some((_, n)) => *n += 1,
                None => entry.push((mode, 1)),
            }
            let acc = centres.get_mut(&city).expect("just inserted");
            acc[0] += lat;
            acc[1] += lon;
            acc[2] += 1.0;
        };

        for s in &self.data.stations {
            let (lat, lon) = match (s.get("lat"), s.get("lon")) {
                (Some(lat), Some(lon)) if truthy(Some(lat)) && truthy(Some(lon)) => (
                    num(Some(lat)).unwrap_or_default(),
                    num(Some(lon)).unwrap_or_default(),
                ),
                _ => continue,
            };
            let mode = match s.get("mode") {
                Some(v) if truthy(Some(v)) => py_str(v),
                _ => "unknown".to_string(),
            };
            bucket(String::from(nearest_city(lat, lon)), mode, lat, lon);
        }
        for s in &self.data.louage_stations {
            let loc = s.get("location");
            let (lat, lon) = match (
                loc.and_then(|l| l.get("lat")),
                loc.and_then(|l| l.get("lon")),
            ) {
                (Some(lat), Some(lon)) if truthy(Some(lat)) && truthy(Some(lon)) => (
                    num(Some(lat)).unwrap_or_default(),
                    num(Some(lon)).unwrap_or_default(),
                ),
                _ => continue,
            };
            let city = match s.get("governorate") {
                Some(g) if truthy(Some(g)) => py_str(g),
                _ => nearest_city(lat, lon).to_string(),
            };
            bucket(city, "louage".to_string(), lat, lon);
        }

        let mut cities: Vec<Value> = Vec::new();
        for name in &order {
            let acc = centres[name];
            if acc[2] <= 0.0 {
                continue;
            }
            let mut by_mode = Map::new();
            for (mode, n) in counts.get(name).map(Vec::as_slice).unwrap_or(&[]) {
                by_mode.insert(mode.clone(), json!(n));
            }
            cities.push(json!({
                "name": name,
                "lat": acc[0] / acc[2],
                "lon": acc[1] / acc[2],
                "station_count": acc[2] as i64,
                "by_mode": by_mode,
            }));
        }
        // Python `sort(key=lambda c: -c["station_count"])` is stable.
        cities.sort_by_key(|c| -c["station_count"].as_i64().unwrap_or_default());
        let count = cities.len();
        json!({ "cities": cities, "count": count })
    }

    /// Nearest stops to a point. Python `Catalog.near`.
    pub fn near(&self, lat: f64, lon: f64, limit: i64) -> Value {
        let mut candidates: Vec<(&Value, f64)> = self
            .data
            .stations
            .iter()
            .filter(|s| truthy(s.get("lat")) && truthy(s.get("lon")))
            .map(|s| {
                let d = haversine_m(
                    lat,
                    lon,
                    num(s.get("lat")).unwrap_or_default(),
                    num(s.get("lon")).unwrap_or_default(),
                );
                (s, d)
            })
            .collect();
        candidates.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

        let total = candidates.len() as i64;
        let take = if limit >= 0 {
            limit.min(total) as usize
        } else {
            total.saturating_add(limit).max(0) as usize
        };
        let near: Vec<Value> = candidates
            .iter()
            .take(take)
            .map(|(s, d)| {
                json!({
                    "id": s.get("id"),
                    "name": s.get("name"),
                    "lat": s.get("lat"),
                    "lon": s.get("lon"),
                    "dist_m": round_int(*d),
                    "lines": s.get("lines_served").cloned().unwrap_or_else(empty_array),
                })
            })
            .collect();
        json!({ "near": near, "query": {"lat": lat, "lon": lon} })
    }

    /// Every line calling at a stop, with where on the line the stop sits.
    pub fn station_detail(&self, station_id: &str) -> Result<Value, CatalogError> {
        let st = self
            .station(station_id)
            .ok_or_else(|| CatalogError::NotFound(format!("Station '{station_id}' not found")))?;

        let mut infos: Vec<Value> = Vec::new();
        let mut seen_lines: HashSet<&str> = HashSet::new();
        let line_ids: &[String] = self
            .lines_by_station
            .get(station_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        for lid in line_ids {
            if !seen_lines.insert(lid.as_str()) {
                continue;
            }
            let Some(ln) = self.line(lid) else { continue };
            let stops = line_stops(ln);
            let mode = canonical_mode(&py_str_or(ln.get("mode"), "bus"));
            let idx = stops
                .iter()
                .position(|s| s.as_str() == Some(station_id))
                .map(|i| i as i64);
            let role = match idx {
                Some(0) => "origin",
                Some(i) if i as usize == stops.len().saturating_sub(1) && !stops.is_empty() => {
                    "terminus"
                }
                _ => "through",
            };
            let direction = match or_value(&[ln.get("terminus"), ln.get("ends")]) {
                Value::Array(t) if t.len() >= 2 => {
                    Some(format!("{} - {}", py_str(&t[0]), py_str(&t[1])))
                }
                _ => {
                    let tail = stops.last();
                    let tail_st = match tail {
                        Some(Value::String(id)) => self.station(id),
                        _ => None,
                    };
                    match tail_st
                        .and_then(|t| t.get("name"))
                        .filter(|n| truthy(Some(n)))
                    {
                        Some(tail_name) => {
                            let head = stops
                                .first()
                                .and_then(|s| s.as_str())
                                .and_then(|id| self.station(id))
                                .and_then(|h| h.get("name"))
                                .filter(|n| truthy(Some(n)))
                                .map(py_str)
                                .unwrap_or_else(|| "?".to_string());
                            Some(format!("{head} - {}", py_str(tail_name)))
                        }
                        None => None,
                    }
                }
            };
            let number = or_value(&[ln.get("number"), ln.get("route_id")]);
            let name = or_value(&[ln.get("name")]);
            let operator = or_value(&[ln.get("operator")]);
            let color = or_value(&[ln.get("color"), ln.get("route_color")]);
            infos.push(json!({
                "line_id": lid,
                "number": number,
                "name": name,
                "mode": mode,
                "mode_label": label_fr(mode),
                "operator": operator,
                "color": color,
                "direction": direction,
                "stops_count": stops.len(),
                "stop_index": idx,
                "role": role,
            }));
        }

        infos.sort_by(|a, b| {
            let key = |li: &Value| {
                (
                    USER_MODES
                        .iter()
                        .position(|m| *m == li["mode"].as_str().unwrap_or(""))
                        .unwrap_or(99),
                    zfill4(&null_as_empty(&li["number"])),
                    null_as_empty(&li["name"]),
                )
            };
            key(a).cmp(&key(b))
        });

        let (primary, extras) = station_mode_inputs(st);
        let declared = station_modes(&primary, &extras);
        let mut merged: Vec<&str> = USER_MODES
            .iter()
            .copied()
            .filter(|m| {
                declared.contains(m) || infos.iter().any(|li| li["mode"].as_str() == Some(*m))
            })
            .collect();
        if declared.contains(&UNCLASSIFIED) && merged.is_empty() {
            merged.push(UNCLASSIFIED);
        }

        let city = match (st.get("lat"), st.get("lon")) {
            (Some(lat), Some(lon)) if truthy(Some(lat)) && truthy(Some(lon)) => {
                match st.get("city") {
                    Some(c) if truthy(Some(c)) => c.clone(),
                    _ => Value::String(
                        nearest_city(
                            num(Some(lat)).unwrap_or_default(),
                            num(Some(lon)).unwrap_or_default(),
                        )
                        .to_string(),
                    ),
                }
            }
            _ => Value::Null,
        };
        let count = infos.len();
        Ok(json!({
            "id": st.get("id").cloned().unwrap_or_else(|| Value::String(station_id.into())),
            "name": st.get("name"),
            "lat": st.get("lat"),
            "lon": st.get("lon"),
            "city": city,
            "modes": merged,
            "lines": infos,
            "count": count,
            "lines_known": count > 0,
        }))
    }

    /// Every line as the list endpoint shows it. Python `Catalog.lines`.
    pub fn lines(&self) -> Value {
        let lines: Vec<Value> = self
            .data
            .lines
            .iter()
            .map(|ln| {
                json!({
                    "id": ln.get("id").cloned().unwrap_or_else(|| Value::String(String::new())),
                    "number": ln.get("number"),
                    "short_name": ln.get("short_name"),
                    "long_name": ln.get("name"),
                    "mode": ln.get("mode").cloned().unwrap_or_else(|| Value::String("bus".into())),
                    "color": ln.get("color"),
                    "route_id": ln.get("route_id"),
                    "stops_count": line_stops(ln).len(),
                })
            })
            .collect();
        json!({ "lines": lines, "count": lines.len() })
    }

    /// A line by id, else the first line with that number. Python `Catalog.line`.
    pub fn line_detail(&self, identifier: &str) -> Result<Value, CatalogError> {
        let line = match self.line(identifier) {
            Some(line) => line.clone(),
            None => match self
                .lines_by_number
                .get(identifier)
                .and_then(|ids| ids.first())
            {
                Some(&i) => self.data.lines[i].clone(),
                None => {
                    return Err(CatalogError::NotFound(format!(
                        "Line '{identifier}' not found"
                    )))
                }
            },
        };
        let stops = self.line_stops(&line);
        Ok(self.line_detail_body(line, stops))
    }

    /// Python `Catalog._stops`.
    fn line_stops(&self, line: &Value) -> Vec<Value> {
        let listed = line_stops(line);
        if let Some(first) = listed.first() {
            if first.is_string() || first.is_number() {
                let mut stops = Vec::new();
                for sid in listed {
                    let Some(id) = sid.as_str() else { continue };
                    let Some(st) = self.station(id) else { continue };
                    let lines = match self.lines_by_station.get(id) {
                        Some(ids) => {
                            Value::Array(ids.iter().map(|i| Value::String(i.clone())).collect())
                        }
                        None => match st.get("lines_served") {
                            Some(v) if truthy(Some(v)) => v.clone(),
                            _ => empty_array(),
                        },
                    };
                    stops.push(json!({
                        "stop_id": st.get("id"),
                        "name": st.get("name"),
                        "lat": st.get("lat"),
                        "lon": st.get("lon"),
                        "lines": lines,
                    }));
                }
                return stops;
            }
            if first.is_object() {
                return listed
                    .iter()
                    .map(|s| {
                        json!({
                            "name": get_or(s, "name", "station", Value::String(String::new())),
                            "lat": get_or(s, "lat", "latitude", Value::Null),
                            "lon": get_or(s, "lon", "longitude", Value::Null),
                            "order": s.get("order"),
                            "schedule": s.get("schedule"),
                        })
                    })
                    .collect();
            }
        }
        line.get("stops")
            .and_then(Value::as_array)
            .map(|stops| {
                stops
                    .iter()
                    .map(|s| {
                        json!({
                            "name": s.get("name"),
                            "lat": s.get("lat"),
                            "lon": s.get("lon"),
                            "order": s.get("order"),
                            "schedule": s.get("schedule"),
                            "stop_id": s.get("stop_id"),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Python `Catalog._line_detail`: per-pair track, never stitched across a
    /// missing pair. Live road/rail geometry is not ported, so a cache miss is
    /// reported as a gap (`needs_geometry`) instead of a fabricated line.
    fn line_detail_body(&self, line: Value, stops: Vec<Value>) -> Value {
        let mode = canonical_mode(&py_str_or(line.get("mode"), "bus"));
        let mut segs: Vec<Value> = Vec::new();
        let mut gaps: Vec<Value> = Vec::new();
        let mut stitched: Vec<Value> = Vec::new();
        let mut complete = true;
        for pair in stops.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if !present(a, "lat") || !present(a, "lon") || !present(b, "lat") || !present(b, "lon")
            {
                continue;
            }
            let from_id = a.get("stop_id").and_then(Value::as_str);
            let to_id = b.get("stop_id").and_then(Value::as_str);
            let gap_m = haversine_m(
                num(a.get("lat")).unwrap_or_default(),
                num(a.get("lon")).unwrap_or_default(),
                num(b.get("lat")).unwrap_or_default(),
                num(b.get("lon")).unwrap_or_default(),
            );
            let mut pts = self.segment_geometry(from_id, to_id);
            let mut source = "cache";
            if pts.is_empty() && matches!(mode, "train" | "metro" | "rail" | "tram") {
                if let (Some(rail), Some(a_lat), Some(a_lon), Some(b_lat), Some(b_lon)) = (
                    self.rail.as_deref(),
                    num(a.get("lat")),
                    num(a.get("lon")),
                    num(b.get("lat")),
                    num(b.get("lon")),
                ) {
                    if let Some(track) = rail.track((a_lat, a_lon), (b_lat, b_lon)) {
                        if track.distance_m >= 0.95 * gap_m {
                            pts = track
                                .geometry
                                .into_iter()
                                .map(|p| json!([p[0], p[1]]))
                                .collect();
                            source = "osm-rail";
                        }
                    }
                }
            }
            if pts.is_empty() && !matches!(mode, "train" | "metro" | "rail" | "tram") {
                if let (Some(road), Some(a_lat), Some(a_lon), Some(b_lat), Some(b_lon)) = (
                    self.road.as_deref(),
                    num(a.get("lat")),
                    num(a.get("lon")),
                    num(b.get("lat")),
                    num(b.get("lon")),
                ) {
                    if let Some(route) = road.route((a_lat, a_lon), (b_lat, b_lon), "car") {
                        if route.distance_m >= 0.95 * gap_m {
                            pts = route
                                .geometry
                                .into_iter()
                                .map(|p| json!([p[0], p[1]]))
                                .collect();
                            source = "osm-road";
                        }
                    }
                }
            }
            let pair_obj = json!({
                "from_stop_id": a.get("stop_id"),
                "to_stop_id": b.get("stop_id"),
                "from_name": a.get("name"),
                "to_name": b.get("name"),
            });
            let has_geometry = !pts.is_empty();
            let mut seg = pair_obj.as_object().cloned().unwrap_or_default();
            seg.insert("has_geometry".into(), json!(has_geometry));
            seg.insert(
                "needs_geometry".into(),
                json!(!has_geometry && gap_m >= GEOMETRY_REQUIRED_M),
            );
            seg.insert("gap_m".into(), round_int(gap_m));
            seg.insert("source".into(), json!(source));
            seg.insert("geometry".into(), Value::Array(pts.clone()));
            segs.push(Value::Object(seg));
            if has_geometry {
                if stitched.is_empty() {
                    stitched.extend(pts);
                } else {
                    stitched.extend(pts.into_iter().skip(1));
                }
            } else if gap_m >= GEOMETRY_REQUIRED_M {
                complete = false;
                let mut gap = pair_obj.as_object().cloned().unwrap_or_default();
                gap.insert("gap_m".into(), round_int(gap_m));
                gap.insert("reason".into(), json!("no_cached_geometry"));
                gaps.push(Value::Object(gap));
            }
        }
        let geometry = if complete && stitched.len() >= 2 {
            let coords: Vec<Value> = stitched
                .iter()
                .map(|p| match p.as_array() {
                    Some(pair) if pair.len() >= 2 => json!([pair[1], pair[0]]),
                    _ => Value::Null,
                })
                .collect();
            json!({"type": "LineString", "coordinates": coords})
        } else {
            Value::Null
        };
        let count = stops.len();
        json!({
            "line": line,
            "stops": stops,
            "count": count,
            "mode": mode,
            "mode_label": label_fr(mode),
            "geometry": geometry,
            "geometry_complete": complete,
            "geometry_segments": segs,
            "gaps": gaps,
        })
    }

    /// Cached polyline between two stops in travel order. Python
    /// `Network.segment_geometry`; live geometry is not consulted here.
    fn segment_geometry(&self, from_id: Option<&str>, to_id: Option<&str>) -> Vec<Value> {
        let (Some(from_id), Some(to_id)) = (from_id, to_id) else {
            return Vec::new();
        };
        let Some(segments) = &self.data.segments else {
            return Vec::new();
        };
        let key = if from_id <= to_id {
            format!("{from_id}|{to_id}")
        } else {
            format!("{to_id}|{from_id}")
        };
        let Some(entry) = segments.get(&key) else {
            return Vec::new();
        };
        let Some(pts) = entry.get("geometry").and_then(Value::as_array) else {
            return Vec::new();
        };
        if pts.is_empty() {
            return Vec::new();
        }
        let mut pts = pts.clone();
        if from_id > to_id {
            pts.reverse();
        }
        pts
    }

    /// Stops, louage hubs, known places and governorate seats by name.
    pub fn search(&self, q: &str, limit: usize, near: Option<(f64, f64)>) -> Value {
        let needle = fold(q);
        if needle.chars().count() < 2 {
            return json!({ "results": [], "query": q, "count": 0 });
        }
        let q_core: Vec<&str> = core_tokens(&needle);
        let q_compact = q_core.concat();

        let matches = |names: &[String]| -> bool {
            for n in names {
                for cand in variants(n) {
                    if cand.is_empty() {
                        continue;
                    }
                    if needle == cand || cand.contains(needle.as_str()) {
                        return true;
                    }
                    let c_core = core_tokens(&cand);
                    if !q_core.is_empty() && q_core.iter().all(|t| c_core.contains(t)) {
                        return true;
                    }
                    if !q_compact.is_empty() && c_core.concat().contains(q_compact.as_str()) {
                        return true;
                    }
                    if !c_core.is_empty()
                        && c_core.iter().all(|t| q_core.contains(t))
                        && c_core.concat() == q_compact
                    {
                        return true;
                    }
                }
            }
            for n in names {
                if !q_compact.is_empty() && q_compact == core_tokens(&fold(n)).concat() {
                    return true;
                }
            }
            false
        };

        let score = |names: &[String]| -> i64 {
            let mut best = 3i64;
            for n in names {
                for cand in variants(n) {
                    if cand.is_empty() {
                        continue;
                    }
                    let c_core = core_tokens(&cand);
                    if cand == needle || c_core.concat() == q_compact {
                        return 0;
                    }
                    if cand.starts_with(needle.as_str()) || needle.starts_with(cand.as_str()) {
                        best = best.min(1);
                    } else if !q_core.is_empty() && q_core.iter().all(|t| c_core.contains(t)) {
                        best = best.min(2);
                    } else if cand.contains(needle.as_str()) {
                        best = best.min(3);
                    }
                }
            }
            best
        };

        let place_governorate = |name: &str| -> Option<&'static str> {
            let folded = fold(name);
            let stop_core = core_tokens(&folded);
            if stop_core.is_empty() {
                return None;
            }
            let stop_compact = stop_core.concat();
            for place in &PLACES {
                let mut candidates: Vec<&str> = vec![place.name_fr, place.name_ar, place.name_en];
                candidates.extend_from_slice(place.aliases);
                for cand in candidates {
                    let cand_fold = fold(cand);
                    let c_core = core_tokens(&cand_fold);
                    if !c_core.is_empty() && c_core.iter().all(|t| stop_core.contains(t)) {
                        return Some(place.governorate);
                    }
                    if !c_core.concat().is_empty() && c_core.concat() == stop_compact {
                        return Some(place.governorate);
                    }
                }
            }
            None
        };

        let mut raw: Vec<Value> = Vec::new();
        for place in &PLACES {
            let mut names: Vec<String> = vec![
                place.name_fr.to_string(),
                place.name_ar.to_string(),
                place.name_en.to_string(),
            ];
            names.extend(place.aliases.iter().map(|a| (*a).to_string()));
            if !matches(&names) {
                continue;
            }
            raw.push(json!({
                "kind": "place",
                "id": format!("place_{}", fold(place.name_fr).replace(' ', "_")),
                "name": place.name_fr,
                "lat": place.lat,
                "lon": place.lon,
                "modes": [],
                "city": place.governorate,
                "score": score(&names),
                "display_name": place.name_fr,
            }));
        }
        for (name, slat, slon) in CITY_SEATS {
            let names = vec![name.to_string()];
            if !matches(&names) {
                continue;
            }
            raw.push(json!({
                "kind": "city",
                "id": format!("city_{name}"),
                "name": name,
                "lat": slat,
                "lon": slon,
                "modes": [],
                "city": name,
                "score": score(&names),
                "display_name": name,
            }));
        }

        let mut order: Vec<String> = Vec::new();
        let mut merged: HashMap<String, Value> = HashMap::new();
        let mut seen_ids: HashSet<String> = HashSet::new();

        for s in &self.data.stations {
            let (lat, lon) = (s.get("lat"), s.get("lon"));
            if !truthy(lat) || !truthy(lon) {
                continue;
            }
            let name = match s.get("name") {
                Some(v) if truthy(Some(v)) => py_str(v),
                _ => String::new(),
            };
            let sid = match s.get("id") {
                Some(v) if truthy(Some(v)) => py_str(v),
                _ => String::new(),
            };
            if seen_ids.contains(&sid) {
                continue;
            }
            let mut names = vec![name.clone()];
            if s.get("name_en").is_some_and(|v| truthy(Some(v))) {
                names.push(py_str(&s["name_en"]));
            }
            if !matches(&names) {
                continue;
            }
            seen_ids.insert(sid.clone());
            let (primary, extras) = station_mode_inputs(s);
            let city = match place_governorate(&name) {
                Some(gov) => gov.to_string(),
                None => nearest_city(num(lat).unwrap_or_default(), num(lon).unwrap_or_default())
                    .to_string(),
            };
            let modes: Vec<Value> = station_modes(&primary, &extras)
                .into_iter()
                .map(|m| Value::String(m.to_string()))
                .collect();
            add_stop(
                &mut order,
                &mut merged,
                &name,
                Value::String(sid),
                lat.cloned().unwrap_or(Value::Null),
                lon.cloned().unwrap_or(Value::Null),
                modes,
                city,
                score(std::slice::from_ref(&name)),
            );
        }
        for s in &self.data.louage_stations {
            let loc = s.get("location");
            let (lat, lon) = (
                loc.and_then(|l| l.get("lat")),
                loc.and_then(|l| l.get("lon")),
            );
            if !truthy(lat) || !truthy(lon) {
                continue;
            }
            let name = or_value(&[s.get("name_fr"), s.get("name_en"), s.get("id")]);
            let name = if truthy(Some(&name)) {
                py_str(&name)
            } else {
                String::new()
            };
            let sid = format!(
                "louage_{}",
                s.get("id").and_then(Value::as_str).unwrap_or("")
            );
            if seen_ids.contains(&sid) {
                continue;
            }
            let names = vec![name.clone()];
            if !matches(&names) {
                continue;
            }
            seen_ids.insert(sid.clone());
            let latf = num(lat).unwrap_or_default();
            let lonf = num(lon).unwrap_or_default();
            let city = match s.get("governorate") {
                Some(g) if truthy(Some(g)) => py_str(g),
                _ => match place_governorate(&name) {
                    Some(gov) => gov.to_string(),
                    None => nearest_city(latf, lonf).to_string(),
                },
            };
            add_stop(
                &mut order,
                &mut merged,
                &name,
                Value::String(sid),
                lat.cloned().unwrap_or(Value::Null),
                lon.cloned().unwrap_or(Value::Null),
                vec![Value::String("louaj".into())],
                city,
                score(&names),
            );
        }
        for key in &order {
            if let Some(v) = merged.get(key) {
                raw.push(v.clone());
            }
        }

        let dist = |r: &Value| -> f64 {
            match near {
                Some((lat, lon)) => haversine_m(
                    lat,
                    lon,
                    r["lat"].as_f64().unwrap_or_default(),
                    r["lon"].as_f64().unwrap_or_default(),
                ),
                None => 0.0,
            }
        };
        let kind_rank = |r: &Value| -> i64 {
            match r["kind"].as_str() {
                Some("city") => 0,
                Some("place") => 1,
                Some("stop") => 2,
                _ => 3,
            }
        };
        raw.sort_by(|a, b| {
            let ka = (
                a["score"].as_i64().unwrap_or_default(),
                kind_rank(a),
                dist(a),
                a["name"].as_str().unwrap_or("").to_string(),
            );
            let kb = (
                b["score"].as_i64().unwrap_or_default(),
                kind_rank(b),
                dist(b),
                b["name"].as_str().unwrap_or("").to_string(),
            );
            ka.partial_cmp(&kb).unwrap_or(std::cmp::Ordering::Equal)
        });

        let count = raw.len();
        let results: Vec<Value> = raw
            .iter()
            .take(limit)
            .map(|r| match r {
                Value::Object(map) => Value::Object(
                    map.iter()
                        .filter(|(k, _)| k.as_str() != "score")
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                ),
                other => other.clone(),
            })
            .collect();
        json!({ "results": results, "query": q, "count": count })
    }
}

/// Python `s.get("mode")` and `s.get("modes") or []` as station mode inputs.
fn station_mode_inputs(s: &Value) -> (String, Vec<String>) {
    let primary = match s.get("mode") {
        Some(v) if truthy(Some(v)) => py_str(v),
        _ => String::new(),
    };
    let extras: Vec<String> = s
        .get("modes")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter(|v| truthy(Some(v)))
                .map(py_str)
                .collect()
        })
        .unwrap_or_default();
    (primary, extras)
}

#[allow(clippy::too_many_arguments)]
fn add_stop(
    order: &mut Vec<String>,
    merged: &mut HashMap<String, Value>,
    name: &str,
    sid: Value,
    lat: Value,
    lon: Value,
    modes: Vec<Value>,
    city: String,
    score: i64,
) {
    let key = fold(name);
    if let Some(existing) = merged.get_mut(&key) {
        let entry_modes = existing["modes"].as_array().cloned().unwrap_or_default();
        for mode in modes {
            if !entry_modes.contains(&mode) {
                if let Some(list) = existing["modes"].as_array_mut() {
                    list.push(mode);
                }
            }
        }
        existing["score"] = json!(score.min(existing["score"].as_i64().unwrap_or(3)));
        return;
    }
    let value = json!({
        "kind": "stop",
        "id": sid,
        "name": pretty(name),
        "lat": lat,
        "lon": lon,
        "modes": modes,
        "city": city,
        "score": score,
        "display_name": display_name(name, &city),
    });
    order.push(key.clone());
    merged.insert(key, value);
}

fn display_name(name: &str, city: &str) -> String {
    let pretty_name = pretty(name);
    if fold(&pretty_name) == fold(city) {
        pretty_name
    } else {
        format!("{pretty_name} · {city}")
    }
}

/// Python `textnorm.fold` variants used by search: folded name, core tokens
/// joined by space, core tokens joined with no separator.
fn variants(name: &str) -> Vec<String> {
    let f = fold(name);
    let core = core_tokens(&f);
    let joined = core.join(" ");
    let compact = core.concat();
    vec![f, joined, compact]
}

fn present(value: &Value, key: &str) -> bool {
    value.get(key).is_some_and(|v| !v.is_null())
}

/// Python `s.get(key, s.get(other, default))`.
fn get_or(value: &Value, key: &str, other: &str, default: Value) -> Value {
    match value.get(key) {
        Some(v) => v.clone(),
        None => value.get(other).cloned().unwrap_or(default),
    }
}

/// Python `a or b or ...`, returning the first truthy value or `null`.
fn or_value(candidates: &[Option<&Value>]) -> Value {
    for v in candidates.iter().flatten() {
        if truthy(Some(v)) {
            return (*v).clone();
        }
    }
    Value::Null
}

/// Python `str(value)` for the JSON scalars the catalog interpolates into
/// labels. Objects/arrays are not used in those positions.
fn py_str(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => "None".to_string(),
        Value::Bool(b) => {
            if *b {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn py_str_of(value: Option<&Value>) -> String {
    value.map(py_str).unwrap_or_default()
}

/// Python `value or default`, for the string defaults the catalog uses.
fn py_str_or(value: Option<&Value>, default: &str) -> String {
    match value {
        Some(v) if truthy(Some(v)) => py_str(v),
        _ => default.to_string(),
    }
}

/// Python `value or ""` used inside sort keys.
fn null_as_empty(value: &Value) -> String {
    if truthy(Some(value)) {
        py_str(value)
    } else {
        String::new()
    }
}

fn num(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64)
}

/// Python `round(x)` — banker's rounding to an integer.
fn round_int(value: f64) -> Value {
    json!(round_dec(value, 0) as i64)
}

/// Python `str.zfill(4)`.
fn zfill4(s: &str) -> String {
    let len = s.chars().count();
    if len >= 4 {
        return s.to_string();
    }
    let pad = 4 - len;
    match s.strip_prefix('-') {
        Some(rest) => format!("-{}{rest}", "0".repeat(pad)),
        None => format!("{}{s}", "0".repeat(pad)),
    }
}

/// `defaultdict` insertion order plus `sorted(key=-count)` (stable).
fn bump(counts: &mut Vec<(String, i64)>, key: &str) {
    match counts.iter_mut().find(|(k, _)| k == key) {
        Some((_, n)) => *n += 1,
        None => counts.push((key.to_string(), 1)),
    }
}

fn by_count(mut counts: Vec<(String, i64)>) -> Map<String, Value> {
    counts.sort_by_key(|(_, n)| -n);
    counts.into_iter().map(|(k, n)| (k, json!(n))).collect()
}

fn point(value: &Value) -> Option<(f64, f64)> {
    let pair = value.as_array()?;
    Some((pair.first()?.as_f64()?, pair.get(1)?.as_f64()?))
}

/// Douglas-Peucker that keeps the original point objects, mirroring Python
/// `simplify(pts, tol)` returning `p for p, k in zip(pts, keep) if k`.
fn simplify_points(points: &[Value], tol: f64) -> Vec<Value> {
    let coords: Vec<[f64; 2]> = points
        .iter()
        .filter_map(|p| point(p).map(|(la, lo)| [la, lo]))
        .collect();
    if coords.len() != points.len() {
        return points.to_vec();
    }
    let kept = simplify(&coords, tol);
    // Map kept coordinates back to their original positions preserving order.
    let mut out = Vec::with_capacity(kept.len());
    let mut used = vec![false; points.len()];
    for k in kept {
        if let Some(pos) = coords
            .iter()
            .enumerate()
            .position(|(i, c)| !used[i] && c[0] == k[0] && c[1] == k[1])
        {
            used[pos] = true;
            out.push(points[pos].clone());
        }
    }
    out
}

fn empty_array() -> Value {
    Value::Array(Vec::new())
}

fn empty_object() -> Value {
    Value::Object(Map::new())
}

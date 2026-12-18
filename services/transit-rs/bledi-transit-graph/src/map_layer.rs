//! Compact storage for the prebuilt GeoJSON map overlays.
//!
//! `map_roads.geojson` and `map_rail.geojson` are echoed almost verbatim by
//! `/api/v1/map/*`, but keeping their parsed `serde_json::Value` trees resident
//! costs hundreds of megabytes. This module streams the file one feature at a
//! time into flat coordinate arrays, a string arena and compact property
//! entries, and serialises the API response directly from that storage.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy)]
struct Prop {
    key: u16,
    off: u32,
    len: u32,
    /// 0 = UTF-8 string in `arena`, 1 = `Value` at `others[off]`.
    kind: u8,
}

/// One map overlay layer in compact form. Coordinates keep source order
/// `[lon, lat]`; the API view swaps them to `[lat, lon]`.
#[derive(Debug, Default)]
pub struct MapLayer {
    coords: Vec<[f64; 2]>,
    coord_off: Vec<u32>,
    props: Vec<Prop>,
    prop_off: Vec<u32>,
    keys: Vec<String>,
    arena: Vec<u8>,
    others: Vec<Value>,
    metadata: Option<Map<String, Value>>,
}

impl MapLayer {
    /// Load a GeoJSON FeatureCollection, keeping only usable LineStrings in
    /// file order (matching the previous `map_layer` filter).
    pub fn load(path: &Path) -> Option<Self> {
        let file = File::open(path).ok()?;
        let mut de = serde_json::Deserializer::from_reader(BufReader::new(file));
        let seed = LayerSeed {
            builder: Builder::new(),
        };
        let builder = seed.deserialize(&mut de).ok()?;
        de.end().ok()?;
        Some(builder.finish())
    }

    pub fn feature_count(&self) -> usize {
        self.coord_off.len().saturating_sub(1)
    }

    /// Serializable view matching Python/Rust `/api/v1/map/*` payload shape.
    pub fn view<'a>(&'a self, kind: &str) -> MapLayerView<'a> {
        MapLayerView {
            layer: self,
            kind: kind.to_string(),
        }
    }

    pub fn to_value(&self, kind: &str) -> Value {
        serde_json::to_value(self.view(kind)).expect("map layer serialises")
    }
}

struct Builder {
    coords: Vec<[f64; 2]>,
    coord_off: Vec<u32>,
    props: Vec<Prop>,
    prop_off: Vec<u32>,
    keys: Vec<String>,
    key_index: HashMap<String, u16>,
    arena: Vec<u8>,
    others: Vec<Value>,
    metadata: Option<Map<String, Value>>,
}

impl Builder {
    fn new() -> Self {
        Self {
            coords: Vec::new(),
            coord_off: vec![0],
            props: Vec::new(),
            prop_off: vec![0],
            keys: Vec::new(),
            key_index: HashMap::new(),
            arena: Vec::new(),
            others: Vec::new(),
            metadata: None,
        }
    }

    fn finish(self) -> MapLayer {
        MapLayer {
            coords: self.coords,
            coord_off: self.coord_off,
            props: self.props,
            prop_off: self.prop_off,
            keys: self.keys,
            arena: self.arena,
            others: self.others,
            metadata: self.metadata,
        }
    }

    fn intern_key(&mut self, key: &str) -> Result<u16, String> {
        if let Some(&id) = self.key_index.get(key) {
            return Ok(id);
        }
        if self.keys.len() >= u16::MAX as usize {
            return Err("too many distinct map property keys".into());
        }
        let id = self.keys.len() as u16;
        self.keys.push(key.to_string());
        self.key_index.insert(key.to_string(), id);
        Ok(id)
    }

    fn push_feature(&mut self, feature: &Value) -> Result<(), String> {
        let Some(geom) = feature.get("geometry") else {
            return Ok(());
        };
        if geom.get("type").and_then(Value::as_str) != Some("LineString") {
            return Ok(());
        }
        let Some(coords) = geom.get("coordinates").and_then(Value::as_array) else {
            return Ok(());
        };
        if coords.len() < 2 {
            return Ok(());
        }
        let start = self.coords.len();
        if start > u32::MAX as usize {
            return Err("map layer coordinates overflow u32".into());
        }
        for c in coords {
            let pair = c
                .as_array()
                .ok_or_else(|| "map coordinate is not an array".to_string())?;
            if pair.len() < 2 {
                return Err("map coordinate has fewer than two values".into());
            }
            let lon = pair[0]
                .as_f64()
                .ok_or_else(|| "map coordinate lon is not a number".to_string())?;
            let lat = pair[1]
                .as_f64()
                .ok_or_else(|| "map coordinate lat is not a number".to_string())?;
            self.coords.push([lon, lat]);
        }
        let end = self.coords.len();
        if end > u32::MAX as usize {
            return Err("map layer coordinates overflow u32".into());
        }
        self.coord_off.push(end as u32);

        if let Some(Value::Object(map)) = feature.get("properties") {
            for (key, value) in map {
                let key_id = self.intern_key(key)?;
                match value {
                    Value::String(s) => {
                        let off = self.arena.len();
                        if off + s.len() > u32::MAX as usize {
                            return Err("map layer string arena overflow u32".into());
                        }
                        self.arena.extend_from_slice(s.as_bytes());
                        self.props.push(Prop {
                            key: key_id,
                            off: off as u32,
                            len: s.len() as u32,
                            kind: 0,
                        });
                    }
                    other => {
                        let idx = self.others.len();
                        if idx > u32::MAX as usize {
                            return Err("map layer property overflow u32".into());
                        }
                        self.others.push(other.clone());
                        self.props.push(Prop {
                            key: key_id,
                            off: idx as u32,
                            len: 0,
                            kind: 1,
                        });
                    }
                }
            }
        }
        let prop_end = self.props.len();
        if prop_end > u32::MAX as usize {
            return Err("map layer properties overflow u32".into());
        }
        self.prop_off.push(prop_end as u32);
        Ok(())
    }
}

struct LayerSeed {
    builder: Builder,
}

impl<'de> DeserializeSeed<'de> for LayerSeed {
    type Value = Builder;

    fn deserialize<D>(self, deserializer: D) -> Result<Builder, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_map(LayerVisitor {
            builder: self.builder,
        })
    }
}

struct LayerVisitor {
    builder: Builder,
}

impl<'de> Visitor<'de> for LayerVisitor {
    type Value = Builder;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a GeoJSON FeatureCollection object")
    }

    fn visit_map<A>(self, mut map: A) -> Result<Builder, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut builder = self.builder;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "features" => {
                    map.next_value_seed(FeaturesSeed {
                        builder: &mut builder,
                    })?;
                }
                "metadata" => {
                    let value: Value = map.next_value()?;
                    builder.metadata = match value {
                        Value::Object(obj) => Some(obj),
                        _ => None,
                    };
                }
                _ => {
                    let _: serde::de::IgnoredAny = map.next_value()?;
                }
            }
        }
        Ok(builder)
    }
}

struct FeaturesSeed<'a> {
    builder: &'a mut Builder,
}

impl<'de> DeserializeSeed<'de> for FeaturesSeed<'_> {
    type Value = ();

    fn deserialize<D>(self, deserializer: D) -> Result<(), D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_seq(FeaturesVisitor {
            builder: self.builder,
        })
    }
}

struct FeaturesVisitor<'a> {
    builder: &'a mut Builder,
}

impl<'de> Visitor<'de> for FeaturesVisitor<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a GeoJSON feature array")
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<(), A::Error>
    where
        A: SeqAccess<'de>,
    {
        while let Some(feature) = seq.next_element::<Value>()? {
            self.builder
                .push_feature(&feature)
                .map_err(serde::de::Error::custom)?;
        }
        Ok(())
    }
}

pub struct MapLayerView<'a> {
    layer: &'a MapLayer,
    kind: String,
}

impl Serialize for MapLayerView<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(Some(2))?;
        map.serialize_entry(
            "features",
            &FeaturesView {
                layer: self.layer,
                kind: &self.kind,
            },
        )?;
        map.serialize_entry("metadata", &MetadataView { layer: self.layer })?;
        map.end()
    }
}

struct FeaturesView<'a> {
    layer: &'a MapLayer,
    kind: &'a str,
}

impl Serialize for FeaturesView<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut seq = serializer.serialize_seq(Some(self.layer.feature_count()))?;
        for idx in 0..self.layer.feature_count() {
            seq.serialize_element(&FeatureView {
                layer: self.layer,
                kind: self.kind,
                idx,
            })?;
        }
        seq.end()
    }
}

struct FeatureView<'a> {
    layer: &'a MapLayer,
    kind: &'a str,
    idx: usize,
}

impl Serialize for FeatureView<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(Some(3))?;
        map.serialize_entry("kind", self.kind)?;
        map.serialize_entry(
            "properties",
            &PropertiesView {
                layer: self.layer,
                idx: self.idx,
            },
        )?;
        map.serialize_entry(
            "geometry",
            &GeometryView {
                layer: self.layer,
                idx: self.idx,
            },
        )?;
        map.end()
    }
}

struct PropertiesView<'a> {
    layer: &'a MapLayer,
    idx: usize,
}

impl Serialize for PropertiesView<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let start = self.layer.prop_off[self.idx] as usize;
        let end = self.layer.prop_off[self.idx + 1] as usize;
        let mut map = serializer.serialize_map(Some(end - start))?;
        for prop in &self.layer.props[start..end] {
            let key = &self.layer.keys[prop.key as usize];
            if prop.kind == 0 {
                let off = prop.off as usize;
                let bytes = &self.layer.arena[off..off + prop.len as usize];
                let value = std::str::from_utf8(bytes)
                    .map_err(|e| serde::ser::Error::custom(format!("map property utf-8: {e}")))?;
                map.serialize_entry(key, value)?;
            } else {
                map.serialize_entry(key, &self.layer.others[prop.off as usize])?;
            }
        }
        map.end()
    }
}

struct GeometryView<'a> {
    layer: &'a MapLayer,
    idx: usize,
}

impl Serialize for GeometryView<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let start = self.layer.coord_off[self.idx] as usize;
        let end = self.layer.coord_off[self.idx + 1] as usize;
        let mut seq = serializer.serialize_seq(Some(end - start))?;
        for point in &self.layer.coords[start..end] {
            seq.serialize_element(&(point[1], point[0]))?;
        }
        seq.end()
    }
}

struct MetadataView<'a> {
    layer: &'a MapLayer,
}

impl Serialize for MetadataView<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let returned = self.layer.feature_count();
        match &self.layer.metadata {
            Some(meta) => {
                let has_returned = meta.contains_key("returned");
                let len = meta.len() + usize::from(!has_returned);
                let mut map = serializer.serialize_map(Some(len))?;
                for (key, value) in meta {
                    if key == "returned" {
                        map.serialize_entry(key, &returned)?;
                    } else {
                        map.serialize_entry(key, value)?;
                    }
                }
                if !has_returned {
                    map.serialize_entry("returned", &returned)?;
                }
                map.end()
            }
            None => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry("returned", &returned)?;
                map.end()
            }
        }
    }
}

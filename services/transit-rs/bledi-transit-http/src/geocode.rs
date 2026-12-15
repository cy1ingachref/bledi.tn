use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::sync::Mutex;

const CACHE_MAX_ENTRIES: usize = 1024;
const DEFAULT_MIN_INTERVAL: Duration = Duration::from_secs(1);
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_FAILURE_TTL: Duration = Duration::from_secs(30);
const DEFAULT_TTL: Duration = Duration::from_secs(3600);
const DEFAULT_CONTACT: &str = "maintainer@bledi.tn";

#[derive(Clone)]
struct CacheEntry {
    at: Instant,
    value: Option<Vec<Value>>,
}

#[derive(Clone)]
pub struct Geocoder {
    client: reqwest::Client,
    base_url: String,
    contact: String,
    ttl: Duration,
    failure_ttl: Duration,
    min_interval: Duration,
    max_entries: usize,
    state: Arc<Mutex<GeocoderState>>,
}

struct GeocoderState {
    cache: HashMap<String, CacheEntry>,
    order: VecDeque<String>,
    last_call: Option<Instant>,
}

impl Geocoder {
    pub fn from_env() -> Result<Self, String> {
        let contact = contact_from_env()?;
        let base_url = std::env::var("NOMINATIM_BASE_URL")
            .unwrap_or_else(|_| "https://nominatim.openstreetmap.org".into());
        let client = reqwest::Client::builder()
            .timeout(DEFAULT_TIMEOUT)
            .build()
            .map_err(|e| format!("geocoder client: {e}"))?;
        Ok(Self {
            client,
            base_url,
            contact,
            ttl: DEFAULT_TTL,
            failure_ttl: DEFAULT_FAILURE_TTL,
            min_interval: DEFAULT_MIN_INTERVAL,
            max_entries: CACHE_MAX_ENTRIES,
            state: Arc::new(Mutex::new(GeocoderState {
                cache: HashMap::new(),
                order: VecDeque::new(),
                last_call: None,
            })),
        })
    }

    pub async fn search(&self, query: &str) -> Option<Vec<Value>> {
        let key = query.trim().to_lowercase();
        if let Some(hit) = self.cache_get(&key).await {
            return hit;
        }

        self.throttle().await;
        let url = format!(
            "{}/search?q={}&countrycodes=tn&limit=3&format=json",
            self.base_url.trim_end_matches('/'),
            url_encode(query)
        );
        let ua = format!(
            "bledi.tn/0.2.0 (transport routing; contact: {})",
            self.contact
        );
        let resp = match self
            .client
            .get(url)
            .header(reqwest::header::USER_AGENT, ua)
            .send()
            .await
        {
            Ok(r) => r,
            Err(err) => {
                tracing::warn!(%err, "nominatim unreachable");
                self.cache_put(key, None).await;
                return None;
            }
        };
        if !resp.status().is_success() {
            tracing::warn!(status = %resp.status(), "nominatim non-success");
            self.cache_put(key, None).await;
            return None;
        }
        let data: Value = match resp.json().await {
            Ok(v) => v,
            Err(err) => {
                tracing::warn!(%err, "nominatim invalid json");
                self.cache_put(key, None).await;
                return None;
            }
        };
        let value = data.as_array().cloned().unwrap_or_default();
        self.cache_put(key, Some(value.clone())).await;
        Some(value)
    }

    async fn cache_get(&self, key: &str) -> Option<Option<Vec<Value>>> {
        let mut st = self.state.lock().await;
        let (expired, value) = match st.cache.get(key) {
            Some(entry) => {
                let ttl = if entry.value.is_some() {
                    self.ttl
                } else {
                    self.failure_ttl
                };
                (entry.at.elapsed() > ttl, entry.value.clone())
            }
            None => return None,
        };
        if expired {
            st.cache.remove(key);
            st.order.retain(|k| k != key);
            return None;
        }
        // mark as recently used
        st.order.retain(|k| k != key);
        st.order.push_back(key.to_string());
        Some(value)
    }

    async fn cache_put(&self, key: String, value: Option<Vec<Value>>) {
        let mut st = self.state.lock().await;
        st.cache.insert(
            key.clone(),
            CacheEntry {
                at: Instant::now(),
                value,
            },
        );
        st.order.retain(|k| k != &key);
        st.order.push_back(key.clone());
        while st.cache.len() > self.max_entries {
            if let Some(old) = st.order.pop_front() {
                st.cache.remove(&old);
            } else {
                break;
            }
        }
    }

    async fn throttle(&self) {
        let wait = {
            let mut st = self.state.lock().await;
            let now = Instant::now();
            let earliest = st
                .last_call
                .map(|last| last + self.min_interval)
                .unwrap_or(now);
            let scheduled = if earliest > now { earliest } else { now };
            st.last_call = Some(scheduled);
            scheduled.checked_duration_since(now)
        };
        if let Some(d) = wait {
            if !d.is_zero() {
                tokio::time::sleep(d).await;
            }
        }
    }
}

pub fn contact_from_env() -> Result<String, String> {
    let value = std::env::var("NOMINATIM_CONTACT")
        .unwrap_or_default()
        .trim()
        .to_string();
    if !value.is_empty() {
        return Ok(value);
    }
    let env = std::env::var("BLEDI_ENV")
        .unwrap_or_default()
        .to_lowercase();
    if env == "prod" || env == "production" {
        return Err("NOMINATIM_CONTACT must be set in production".into());
    }
    Ok(DEFAULT_CONTACT.into())
}

fn url_encode(s: &str) -> String {
    // minimal percent-encoding for query value; reqwest doesn't expose encode helper.
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push_str("%20"),
            _ => {
                out.push('%');
                out.push(hex((b >> 4) & 0xF));
                out.push(hex(b & 0xF));
            }
        }
    }
    out
}

fn hex(n: u8) -> char {
    match n {
        0..=9 => (b'0' + n) as char,
        _ => (b'A' + (n - 10)) as char,
    }
}

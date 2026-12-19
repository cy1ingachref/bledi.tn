//! bledi-transit-server: composition root for the Rust transit service (R1).
//!
//! Env config, JSON tracing with request ids, graceful shutdown, and a
//! `--healthcheck` subcommand so the image needs no curl. `tokio-uring` is an
//! optional feature, off by default (Linux-only; CPU-bound routing).

use std::io::Read;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use bledi_transit_application::service_info;
use bledi_transit_graph::overlay_foot::OverlayFootGraph;
use bledi_transit_graph::road_graph::RoadGraph;
use bledi_transit_http::{router, AppState};
use clap::{Parser, Subcommand};
use serde::Deserialize;
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(name = "bledi-transit-server", version)]
struct Args {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Exit 0 if the service at --health-url answers, non-zero otherwise.
    Healthcheck {
        #[arg(long, default_value = "http://127.0.0.1:8000/api/v1/health")]
        health_url: String,
    },
}

#[derive(Debug, Deserialize)]
struct Config {
    #[serde(default = "default_port")]
    port: u16,
    #[serde(default = "default_profile")]
    data_profile: String,
    #[serde(default = "default_concurrency")]
    concurrency: usize,
}

fn default_port() -> u16 {
    8000
}
fn default_profile() -> String {
    "legacy".into()
}
fn default_concurrency() -> usize {
    128
}

const SEED_FILE: &str = "seed_all_tunisia_routes.tagged.json";

/// `BLEDI_DATA_DIR`, else the first ancestor `data/` holding the requested
/// profile's seed. The binary is usually run from the repo root or
/// `services/transit-rs`.
fn resolve_data_dir(profile: &str) -> PathBuf {
    if let Some(dir) = std::env::var_os("BLEDI_DATA_DIR") {
        return PathBuf::from(dir);
    }
    let seed = if profile == "open" {
        bledi_transit_graph::catalog_data::OPEN_SEED_FILE
    } else {
        SEED_FILE
    };
    std::env::current_dir()
        .ok()
        .and_then(|cwd| {
            cwd.ancestors()
                .map(|a| a.join("data"))
                .find(|d| d.join(seed).is_file())
        })
        .unwrap_or_else(|| PathBuf::from("data"))
}

impl Config {
    fn from_env() -> Result<Self, String> {
        dotenvy_like();
        Ok(Self {
            port: std::env::var("PORT")
                .ok()
                .map(|s| s.parse().map_err(|_| "invalid PORT"))
                .transpose()?
                .unwrap_or_else(default_port),
            data_profile: std::env::var("DATA_PROFILE").unwrap_or_else(|_| default_profile()),
            concurrency: std::env::var("CONCURRENCY_LIMIT")
                .ok()
                .map(|s| s.parse().map_err(|_| "invalid CONCURRENCY_LIMIT"))
                .transpose()?
                .unwrap_or_else(default_concurrency),
        })
    }

    fn validate(&self) -> Result<(), String> {
        match self.data_profile.as_str() {
            "legacy" | "open" => Ok(()),
            other => Err(format!(
                "unsupported DATA_PROFILE {other:?}; expected 'legacy' or 'open'"
            )),
        }
    }
}

/// Best-effort .env loading without adding a dependency in the scaffold.
fn dotenvy_like() {
    if let Ok(text) = std::fs::read_to_string(".env") {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                if std::env::var(k.trim()).is_err() {
                    std::env::set_var(k.trim(), v.trim().trim_matches('"'));
                }
            }
        }
    }
}

/// Load the road graph unless the checkout still has a Git LFS pointer.
fn load_road_graph(path: &Path) -> Option<RoadGraph> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 64];
    let read = file.read(&mut head).ok()?;
    if head[..read].starts_with(b"version https://git-lfs.github.com/spec/v1") {
        tracing::warn!(path = %path.display(), "road graph is an LFS pointer; live road geometry disabled");
        return None;
    }
    RoadGraph::load(path)
}

async fn health_ok(url: &str) -> bool {
    // No curl in the image: a tiny std TCP GET, checking the status line.
    use std::io::{Read, Write};
    use std::net::TcpStream;
    let rest = url.strip_prefix("http://").unwrap_or(url);
    let (hostport, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (rest, "/".into()),
    };
    let mut stream = match TcpStream::connect(hostport) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let req = format!("GET {path} HTTP/1.1\r\nHost: {hostport}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut buf = String::new();
    if stream.read_to_string(&mut buf).is_err() {
        return false;
    }
    buf.starts_with("HTTP/1.1 200") || buf.starts_with("HTTP/1.0 200")
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_current_span(true)
        .init();

    let args = Args::parse();
    if let Some(Commands::Healthcheck { health_url }) = args.command {
        return if health_ok(&health_url).await {
            Ok(())
        } else {
            eprintln!("healthcheck failed: {health_url}");
            std::process::exit(1);
        };
    }

    let config = Config::from_env().map_err(|e| format!("invalid config: {e}"))?;
    config
        .validate()
        .map_err(|e| format!("invalid config: {e}"))?;
    let data_dir = resolve_data_dir(&config.data_profile);
    let graph = match bledi_transit_graph::load_for_profile(&data_dir, &config.data_profile) {
        Ok(graph) => {
            tracing::info!(
                path = %data_dir.display(),
                stations = graph.stations.len(),
                lines = graph.lines.len(),
                "loaded routing graph"
            );
            Some(Arc::new(graph))
        }
        Err(err) => {
            // Serve health/root, but routing endpoints answer 503 rather than
            // inventing a network.
            tracing::error!(path = %data_dir.display(), %err, "routing graph unavailable");
            None
        }
    };
    let rail = bledi_transit_graph::rail_graph::RailGraph::load(&data_dir.join("rail_graph.npz"))
        .map(Arc::new);
    if rail.is_some() {
        tracing::info!("loaded rail track graph");
    }
    let road = load_road_graph(&data_dir.join("road_graph.npz")).map(Arc::new);
    if road.is_some() {
        tracing::info!("loaded full OSM road graph");
    }
    let catalog = match bledi_transit_graph::catalog_data::CatalogData::load_for_profile(
        &data_dir,
        &config.data_profile,
    ) {
        Ok(data) => {
            tracing::info!(
                stations = data.stations.len(),
                lines = data.lines.len(),
                "loaded catalog data"
            );
            Some(Arc::new(
                bledi_transit_application::catalog::Catalog::with_geometry(
                    data,
                    rail.clone(),
                    road.clone(),
                ),
            ))
        }
        Err(err) => {
            tracing::error!(path = %data_dir.display(), %err, "catalog data unavailable");
            None
        }
    };
    let geocoder = match bledi_transit_http::geocode::Geocoder::from_env() {
        Ok(g) => Some(Arc::new(g)),
        Err(err) => {
            tracing::error!(%err, "geocoder unavailable");
            None
        }
    };
    let taxi = bledi_transit_application::taxi_geometry::TaxiGeometry::load(
        &data_dir.join("taxi_geometry.json"),
    )
    .map(Arc::new);
    if taxi.is_some() {
        tracing::info!("loaded cached taxi geometry");
    }
    // In the live profile the full road graph serves every foot leg; the
    // main-road overlay is only a degraded fallback and would duplicate the
    // parsed map_roads data for nothing.
    let foot_overlay = if road.is_some() {
        None
    } else {
        OverlayFootGraph::load(&data_dir.join("map_roads.geojson")).map(Arc::new)
    };
    if foot_overlay.is_some() {
        tracing::info!("loaded main-road pedestrian overlay");
    }
    // Liveness is always up; readiness requires the essential data used by
    // route planning and the catalog. /api/v1/health and /ready report it.
    let ready = graph.is_some() && catalog.is_some();
    let seed_file = if config.data_profile == "open" {
        bledi_transit_graph::catalog_data::OPEN_SEED_FILE
    } else {
        SEED_FILE
    }
    .to_string();
    let state = AppState {
        info: service_info(&config.data_profile),
        ready,
        graph,
        catalog,
        geocoder,
        seed_file,
        rail,
        foot_overlay_file: foot_overlay.is_some(),
        foot_overlay,
        road,
        taxi,
    };
    let app: Router = router(state, config.concurrency);
    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, "transit-rs listening");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            tracing::warn!("failed to install ctrl-c handler");
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutdown signal received");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_are_explicit() {
        assert_eq!(default_port(), 8000);
        assert_eq!(default_profile(), "legacy");
        assert_eq!(default_concurrency(), 128);
    }

    #[test]
    fn config_rejects_unknown_data_profile() {
        let mut config = Config::from_env().expect("config from environment");
        config.data_profile = "mystery".into();
        assert!(config.validate().is_err());
        config.data_profile = "open".into();
        assert!(config.validate().is_ok());
        config.data_profile = "legacy".into();
        assert!(config.validate().is_ok());
    }
}

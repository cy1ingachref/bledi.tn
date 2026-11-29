//! Application services for the transit route API (R1 scaffold).
//! Concrete routing behaviour is ported in R2-R5; this crate defines the
//! contract the HTTP layer uses so the scaffold can serve health endpoints.

use bledi_transit_domain::Mode;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ServiceInfo {
    pub service: &'static str,
    pub version: &'static str,
    pub data_profile: String,
    pub modes: Vec<&'static str>,
}

/// Build-time service metadata; no fabricated data is loaded in R1.
pub fn service_info(data_profile: &str) -> ServiceInfo {
    ServiceInfo {
        service: "bledi.tn",
        version: env!("CARGO_PKG_VERSION"),
        data_profile: data_profile.to_string(),
        modes: vec![
            Mode::Bus.as_str(),
            Mode::Rural.as_str(),
            Mode::Tram.as_str(),
            Mode::Metro.as_str(),
            Mode::Train.as_str(),
            Mode::Louaj.as_str(),
            Mode::Taxi.as_str(),
            Mode::Walk.as_str(),
        ],
    }
}

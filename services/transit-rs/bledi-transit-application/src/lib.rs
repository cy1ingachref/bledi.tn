//! Application services for the transit route API (R1 scaffold).
//! Concrete routing behaviour is ported in R2-R5; this crate defines the
//! contract the HTTP layer uses so the scaffold can serve health endpoints.

use bledi_transit_domain::modes::USER_MODES;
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
        modes: USER_MODES.to_vec(),
    }
}

pub mod router;

pub mod catalog;

pub mod planner;

pub mod present;

pub mod route;

pub mod taxi_geometry;

pub mod transit;

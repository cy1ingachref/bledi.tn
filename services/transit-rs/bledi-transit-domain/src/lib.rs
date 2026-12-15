//! Pure domain logic for the transit service, ported from Python
//! `services/transit/src/bledi_transit/domain/` with file-for-file parity.
//!
//! Mode convention (owner decision, Nov 2026): Tunis light rail and TGM use
//! `metro`, never `tram`. Genuine trams stay `tram`. Raw seed modes drive
//! speed; canonical modes fold `rail` to `train` for labels and fares.

pub mod cities;
pub mod fares;
pub mod geo;
pub mod mode_defaults;
pub mod modes;
pub mod places;
pub mod stations;
pub mod textnorm;
pub mod timetable;
pub mod tunables;

pub use geo::haversine_m;
pub use modes::{canonical_mode, resolve_allowed_modes};

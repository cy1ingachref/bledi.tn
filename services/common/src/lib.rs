//! Shared, service-independent helpers for bledi.tn Rust services.
//!
//! Extracted from `services/accounts` in R1b so accounts and transit-rs use
//! the same CORS rules, fixed-window limiter, trust-proxy client IP logic,
//! error JSON shapes and env helpers. No behaviour changes: accounts keeps its
//! existing API and tests, re-exporting these modules from its own paths.

pub mod cors;
pub mod env;
pub mod error;
pub mod rate_limit;

pub use cors::{
    allowed_origins_from, layer as cors_layer, parse_allowed_origins, DEFAULT_ALLOWED_ORIGINS,
};
pub use env::{trust_proxy_from_env, trust_proxy_from_value};
pub use rate_limit::{client_ip, Decision, Limit, RateLimiter, RateLimits};

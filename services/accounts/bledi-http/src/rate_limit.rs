//! Fixed-window limiter and trust-proxy client IP now live in `bledi-common`;
//! re-exported here so accounts handlers and tests keep their existing paths.

pub use bledi_common::rate_limit::{client_ip, Decision, Limit, RateLimiter, RateLimits};

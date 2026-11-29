//! CORS rules now live in `bledi-common`; re-exported here so existing paths
//! (`bledi_http::cors::*`) and all their tests keep working unchanged.

pub use bledi_common::cors::{
    allowed_origins_from, layer, parse_allowed_origins, DEFAULT_ALLOWED_ORIGINS,
};

//! Export the Rust-generated OpenAPI document as JSON for the CI contract diff.

use bledi_transit_http::ApiDoc;
use utoipa::OpenApi;

fn main() {
    let doc = ApiDoc::openapi();
    println!(
        "{}",
        serde_json::to_string_pretty(&doc).expect("serialize OpenAPI")
    );
}

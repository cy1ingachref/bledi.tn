//! A generic error JSON body shared by both services. Service-specific error
//! enums (e.g. accounts `ApiError`) keep their own mapping but render through
//! these helpers so the public JSON shape stays identical.

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

/// `{"error": "internal"}` for 5xx — never leak a detail string.
pub fn internal_error() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"error": "internal"})),
    )
        .into_response()
}

/// `{"error": <message>, "code": <snake_case>}` for 4xx.
pub fn client_error(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
    (status, Json(json!({"error": message.into(), "code": code}))).into_response()
}

/// 429 with the stable `rate_limited` code and a `Retry-After` header.
pub fn rate_limited(retry_after_secs: u64) -> Response {
    let mut response = (
        StatusCode::TOO_MANY_REQUESTS,
        Json(json!({
            "error": "Too many requests",
            "code": "rate_limited",
            "retry_after_secs": retry_after_secs,
        })),
    )
        .into_response();
    response
        .headers_mut()
        .insert(header::RETRY_AFTER, HeaderValue::from(retry_after_secs));
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    #[tokio::test]
    async fn bodies_match_the_documented_shape() {
        let r = internal_error();
        assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let b = r.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&b).unwrap(),
            json!({"error": "internal"})
        );

        let r = rate_limited(7);
        assert_eq!(r.headers()[header::RETRY_AFTER], "7");
        let b = r.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&b).unwrap()["code"],
            "rate_limited"
        );
    }
}

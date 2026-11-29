//! Shared env helpers for both Rust services. No credentials are logged.

/// True when `TRUST_PROXY_HEADERS` is `1` or `true` (case-insensitive).
/// Only enable behind a proxy that *overwrites* `X-Forwarded-For`.
pub fn trust_proxy_from_env() -> bool {
    std::env::var("TRUST_PROXY_HEADERS").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

/// Same rule applied to an arbitrary value (used by config tests).
pub fn trust_proxy_from_value(value: Option<&str>) -> bool {
    value.is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trust_proxy_values() {
        assert!(trust_proxy_from_value(Some("1")));
        assert!(trust_proxy_from_value(Some("TRUE")));
        assert!(!trust_proxy_from_value(Some("0")));
        assert!(!trust_proxy_from_value(None));
    }
}

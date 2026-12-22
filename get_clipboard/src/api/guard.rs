use axum::{
    Json,
    extract::Request,
    http::{HeaderMap, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde_json::json;

/// Any website can send requests to this port. Only the app, the dashboard and
/// local tools, which send no `Origin`, may read or change the history.
pub async fn reject_foreign_requests(request: Request, next: Next) -> Response {
    if is_trusted(request.headers()) {
        return next.run(request).await;
    }
    let message = "Requests from other websites are not allowed";
    (StatusCode::FORBIDDEN, Json(json!({ "error": message }))).into_response()
}

fn is_trusted(headers: &HeaderMap) -> bool {
    let value = |name| {
        headers
            .get(name)
            .map(|value| value.to_str().unwrap_or_default())
    };
    // Checking the host as well stops websites whose domain points here.
    value(header::HOST).is_none_or(is_local_host)
        && value(header::ORIGIN).is_none_or(is_local_origin)
        && headers
            .get("sec-fetch-site")
            .is_none_or(|site| site != "cross-site")
}

fn is_local_origin(origin: &str) -> bool {
    origin == "tauri://localhost" || origin.strip_prefix("http://").is_some_and(is_local_host)
}

fn is_local_host(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    matches!(name, "localhost" | "127.0.0.1" | "tauri.localhost")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trusted(headers: &[(&'static str, &'static str)]) -> bool {
        let headers = headers
            .iter()
            .map(|(name, value)| {
                (
                    header::HeaderName::from_static(name),
                    header::HeaderValue::from_static(value),
                )
            })
            .collect();
        is_trusted(&headers)
    }

    #[test]
    fn only_local_callers_are_trusted() {
        assert!(trusted(&[("host", "localhost:3016")]));
        assert!(trusted(&[
            ("host", "127.0.0.1:3016"),
            ("origin", "http://localhost:5173")
        ]));
        assert!(!trusted(&[
            ("host", "localhost:3016"),
            ("origin", "https://example.com")
        ]));
        assert!(!trusted(&[("host", "attacker.example:3016")]));
        assert!(!trusted(&[
            ("host", "localhost:3016"),
            ("sec-fetch-site", "cross-site")
        ]));
    }
}

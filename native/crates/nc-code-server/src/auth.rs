//! Bearer/cookie/query token authentication for the HTTP + WebSocket surface.
//!
//! The TS server protects `/api/*` and `/ws*` with `ZCODE_SERVER_AUTH_TOKEN`
//! (`packages/server/src/http.ts`). The Rust server previously carried the token only
//! in `ServerOptions` for `/api/server-info`; this module makes the token an actual
//! admission check instead of a cosmetic flag.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use percent_encoding::percent_decode_str;
use serde_json::json;

const COOKIE_NAME: &str = "zcode_lite_token";
const TOKEN_HEADER: &str = "x-zcode-token";

#[derive(Clone)]
pub struct AuthState {
    token: Arc<String>,
}

impl AuthState {
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: Arc::new(token.into()),
        }
    }
}

/// Protect exactly the paths the TS server protects: `/api/*` and `/ws*`.
/// Static assets and `/healthz` stay reachable so a browser can bootstrap and so
/// liveness probes keep working.
pub async fn require_token(
    State(state): State<AuthState>,
    request: Request,
    next: Next,
) -> Response {
    let query = query_token(request.uri().query());
    if !is_protected_path(request.uri().path()) {
        let mut response = next.run(request).await;
        // `startprod` opens `/?token=...`; issue the same cookie there so the
        // renderer's later `/api/*` and `/ws` requests authenticate.
        if let Some(token) = query {
            if constant_time_eq(token.as_bytes(), state.token.as_bytes()) {
                if let Ok(cookie) = header::HeaderValue::from_str(&format!(
                    "{COOKIE_NAME}={}; Path=/; HttpOnly; SameSite=Lax",
                    state.token
                )) {
                    response.headers_mut().append(header::SET_COOKIE, cookie);
                }
            }
        }
        return response;
    }
    let presented = extract_token(&request);
    match presented {
        Some(token) if constant_time_eq(token.as_bytes(), state.token.as_bytes()) => {
            let mut response = next.run(request).await;
            // A browser cannot add an Authorization header to a WebSocket upgrade;
            // visiting `?token=` must leave a cookie so subsequent `/api/*` fetches
            // and the WS upgrade authenticate without rewriting the UI.
            if query.is_some() {
                if let Ok(cookie) = header::HeaderValue::from_str(&format!(
                    "{COOKIE_NAME}={}; Path=/; HttpOnly; SameSite=Lax",
                    state.token
                )) {
                    response.headers_mut().append(header::SET_COOKIE, cookie);
                }
            }
            response
        }
        _ => (
            StatusCode::UNAUTHORIZED,
            axum::Json(json!({ "error": "Unauthorized" })),
        )
            .into_response(),
    }
}

pub fn is_protected_path(path: &str) -> bool {
    path == "/ws" || path.starts_with("/ws/") || path == "/api" || path.starts_with("/api/")
}

fn extract_token(request: &Request) -> Option<String> {
    let headers = request.headers();
    if let Some(value) = bearer(headers) {
        return Some(value);
    }
    if let Some(value) = headers
        .get(TOKEN_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Some(value.to_string());
    }
    if let Some(value) = query_token(request.uri().query()) {
        return Some(value);
    }
    cookie_token(headers)
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?.trim();
    let (scheme, value) = raw.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn query_token(query: Option<&str>) -> Option<String> {
    for pair in query?.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if key == "token" {
            let decoded = percent_decode_str(value).decode_utf8().ok()?;
            let decoded = decoded.trim();
            if !decoded.is_empty() {
                return Some(decoded.to_string());
            }
        }
    }
    None
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    for header in headers.get_all(header::COOKIE) {
        let Ok(raw) = header.to_str() else {
            continue;
        };
        for part in raw.split(';') {
            let Some((name, value)) = part.trim().split_once('=') else {
                continue;
            };
            if name == COOKIE_NAME {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    None
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right) {
        diff |= a ^ b;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_paths_match_the_ts_surface() {
        for path in [
            "/api",
            "/api/server-info",
            "/ws",
            "/ws/host",
            "/ws/remote/1",
        ] {
            assert!(is_protected_path(path), "{path}");
        }
        for path in ["/", "/healthz", "/index.html", "/assets/app.js"] {
            assert!(!is_protected_path(path), "{path}");
        }
    }

    #[test]
    fn token_comparison_is_constant_time_and_exact() {
        assert!(constant_time_eq(b"secret", b"secret"));
        assert!(!constant_time_eq(b"secret", b"secreT"));
        assert!(!constant_time_eq(b"secret", b"secret-longer"));
    }
}

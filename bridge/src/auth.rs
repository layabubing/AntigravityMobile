use axum::{
    extract::{Request, State},
    http::header::AUTHORIZATION,
    middleware::Next,
    response::Response,
};

use crate::{error::BridgeError, routes::AppState};

pub async fn require_bearer_auth(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, BridgeError> {
    let expected = state.config.auth_token.as_str();

    if let Some(header_val) = req.headers().get(AUTHORIZATION) {
        let header_str = header_val
            .to_str()
            .map_err(|_| BridgeError::Unauthorized("invalid authorization header".into()))?;
        if let Some(provided) = header_str.strip_prefix("Bearer ") {
            if constant_time_eq(provided.as_bytes(), expected.as_bytes()) {
                return Ok(next.run(req).await);
            }
        }
    }

    if let Some(query) = req.uri().query() {
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            if key == "token" && constant_time_eq(value.as_bytes(), expected.as_bytes()) {
                return Ok(next.run(req).await);
            }
        }
    }

    Err(BridgeError::Unauthorized(
        "missing or invalid bearer token".into(),
    ))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

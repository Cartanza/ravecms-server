use crate::models::AppState;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Json},
    Router,
};
use serde_json::json;
use std::sync::Arc;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/json/{name}/{*path}", axum::routing::any(headless_json_proxy))
}

// ---------------------------------------------------------------------------
// GET /plugin/json/{name}/{*path}
// ---------------------------------------------------------------------------
pub async fn headless_json_proxy(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    Path((name, path)): Path<(String, String)>,
    body: String,
) -> impl IntoResponse {
    let ip = addr.ip().to_string();
    tracing::info!("Headless API proxy: name={}, path={}, ip={}, body_len={}", name, path, ip, body.len());
    match state.plugin_manager.invoke_headless_api(&name, &path, &body, &ip, &state.db).await {
        Ok(json_str) => {
            match serde_json::from_str::<serde_json::Value>(&json_str) {
                Ok(val) => (StatusCode::OK, Json(val)).into_response(),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("Plugin returned invalid JSON: {}", e) })),
                ).into_response(),
            }
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ).into_response(),
    }
}

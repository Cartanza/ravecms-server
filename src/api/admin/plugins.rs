use crate::models::AppState;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde_json::json;
use std::sync::Arc;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/plugins", get(list_plugins))
        .route("/plugins/{name}", get(get_plugin))
        .route("/plugins/{name}/reload", post(reload_plugin))
        .route("/plugins/{name}/kv", get(list_kv).post(set_kv))
        .route("/plugins/{name}/kv/{key}", get(get_kv_key).delete(delete_kv_key))
}

// ---------------------------------------------------------------------------
// GET /ghost/api/admin/plugins
// ---------------------------------------------------------------------------
pub async fn list_plugins(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let plugins = state.plugin_manager.all_sorted_by_priority().await;
    let list: Vec<serde_json::Value> = plugins
        .iter()
        .map(|p| {
            json!({
                "name": p.manifest.plugin.name,
                "version": p.manifest.plugin.version,
                "description": p.manifest.plugin.description,
                "author": p.manifest.plugin.author,
                "hooks": {
                    "sidebar_item": p.manifest.hooks.sidebar_item,
                    "post_transform": p.manifest.hooks.post_transform,
                    "background_jobs": p.manifest.hooks.background_jobs,
                    "priority": p.manifest.hooks.priority,
                },
                "permissions": {
                    "data": p.manifest.permissions.data,
                    "http_outbound": p.manifest.http_outbound_allowed(),
                },
            })
        })
        .collect();

    Json(json!({ "plugins": list }))
}

// ---------------------------------------------------------------------------
// GET /ghost/api/admin/plugins/:name
// ---------------------------------------------------------------------------
pub async fn get_plugin(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    match state.plugin_manager.get(&name).await {
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "Plugin not found" }))).into_response(),
        Some(p) => Json(json!({
            "plugin": {
                "name": p.manifest.plugin.name,
                "version": p.manifest.plugin.version,
                "description": p.manifest.plugin.description,
                "author": p.manifest.plugin.author,
                "hooks": {
                    "sidebar_item": p.manifest.hooks.sidebar_item,
                    "post_transform": p.manifest.hooks.post_transform,
                    "background_jobs": p.manifest.hooks.background_jobs,
                    "priority": p.manifest.hooks.priority,
                },
                "permissions": {
                    "data": p.manifest.permissions.data,
                    "http_outbound": p.manifest.http_outbound_allowed(),
                },
            }
        }))
        .into_response(),
    }
}

// ---------------------------------------------------------------------------
// POST /ghost/api/admin/plugins/:name/reload
// Hot-reload a single plugin (re-reads plugin.toml + re-compiles plugin.wasm).
// ---------------------------------------------------------------------------
pub async fn reload_plugin(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    let plugins_dir = std::path::Path::new("./plugins");
    match state.plugin_manager.reload_plugin(&name, plugins_dir).await {
        Ok(_) => Json(json!({ "reloaded": name })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// GET  /ghost/api/admin/plugins/:name/kv
// List all KV keys for the plugin.
// ---------------------------------------------------------------------------
pub async fn list_kv(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    match crate::plugins::kv::kv_list_keys(&state.db, &name, "").await {
        Ok(keys) => Json(json!({ "keys": keys })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// POST /ghost/api/admin/plugins/:name/kv
// Set a KV value: body = { "key": "...", "value": "..." }
// ---------------------------------------------------------------------------
#[derive(serde::Deserialize)]
pub struct KvSetBody {
    pub key: String,
    pub value: String,
}

pub async fn set_kv(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Json(body): Json<KvSetBody>,
) -> impl IntoResponse {
    match crate::plugins::kv::kv_set(&state.db, &name, &body.key, &body.value).await {
        Ok(_) => Json(json!({ "ok": true })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// GET /ghost/api/admin/plugins/:name/kv/:key
// ---------------------------------------------------------------------------
pub async fn get_kv_key(
    State(state): State<Arc<AppState>>,
    Path((name, key)): Path<(String, String)>,
) -> impl IntoResponse {
    match crate::plugins::kv::kv_get(&state.db, &name, &key).await {
        Ok(Some(v)) => Json(json!({ "key": key, "value": v })).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "error": "Key not found" }))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// DELETE /ghost/api/admin/plugins/:name/kv/:key
// ---------------------------------------------------------------------------
pub async fn delete_kv_key(
    State(state): State<Arc<AppState>>,
    Path((name, key)): Path<(String, String)>,
) -> impl IntoResponse {
    match crate::plugins::kv::kv_delete(&state.db, &name, &key).await {
        Ok(_) => Json(json!({ "deleted": key })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

//! Admin API: Custom theme settings.
//! 
//! Read and update custom theme configuration (theme-specific settings).
//! Stored in theme yaml files.
//! 
//! # Endpoints
//! - `GET /custom_theme_settings` - Get theme settings
//! - `PUT /custom_theme_settings` - Update theme settings

use axum::{
    routing::{get, put},
    Router,
    response::{Json, IntoResponse},
    extract::{State},
};
use serde_json::{json};
use crate::models::AppState;
use std::sync::Arc;
use serde::{Deserialize};
use std::path::PathBuf;
use tokio::fs;

#[derive(Deserialize)]
struct EditCustomSettingsRequest {
    custom_theme_settings: serde_json::Value,
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/custom_theme_settings", get(browse_settings))
        .route("/custom_theme_settings", put(edit_settings))
}

async fn browse_settings(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let active_theme = state.settings.get_string("active_theme").await.unwrap_or(None).unwrap_or_else(|| "source".to_string());
    
    // 1. Get definitions from theme package.json
    let package_path = PathBuf::from("./content/themes").join(&active_theme).join("package.json");
    let mut definitions = serde_json::Map::new();
    
    if let Ok(content) = fs::read_to_string(package_path).await {
        if let Ok(pkg) = serde_json::from_str::<serde_json::Value>(&content) {
            if let Some(custom) = pkg.get("config").and_then(|c| c.get("custom")).and_then(|c| c.as_object()) {
                definitions = custom.clone();
            }
        }
    }

    // 2. Get current values
    let current_values = state.custom_settings.read().await.clone();
    let values_map = current_values.as_object();

    // 3. Merge
    let mut custom_theme_settings = Vec::new();
    for (key, def) in definitions {
        let mut item = def.clone();
        if let Some(obj) = item.as_object_mut() {
            obj.insert("key".to_string(), json!(key));
            
            // Override value if it exists in DB
            if let Some(val) = values_map.and_then(|m| m.get(&key)) {
                obj.insert("value".to_string(), val.clone());
            } else if let Some(default) = obj.get("default") {
                obj.insert("value".to_string(), default.clone());
            }
        }
        custom_theme_settings.push(item);
    }

    Json(json!({ "custom_theme_settings": custom_theme_settings }))
}

async fn edit_settings(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<EditCustomSettingsRequest>,
) -> impl IntoResponse {
    let active_theme = state.settings.get_string("active_theme").await.unwrap_or(None).unwrap_or_else(|| "source".to_string());
    
    if let serde_json::Value::Array(arr) = payload.custom_theme_settings {
        for item in arr {
            if let (Some(key), Some(value)) = (item.get("key").and_then(|v| v.as_str()), item.get("value")) {
                let r#type = item.get("type").and_then(|v| v.as_str()).unwrap_or("string");
                // Persist to database
                let value_str = if value.is_string() {
                    value.as_str().unwrap().to_string()
                } else {
                    value.to_string()
                };

                let existing = sqlx::query!(
                    "SELECT id FROM custom_theme_settings WHERE theme = ? AND `key` = ?",
                    active_theme, key
                )
                .fetch_optional(&state.db)
                .await;

                match existing {
                    Ok(Some(row)) => {
                        let _ = sqlx::query!(
                            "UPDATE custom_theme_settings SET value = ?, type = ? WHERE id = ?",
                            value_str, r#type, row.id
                        )
                        .execute(&state.db)
                        .await;
                    }
                    _ => {
                        let id = {
                            let mut rng = rand::thread_rng();
                            let bytes: [u8; 12] = rand::Rng::gen(&mut rng);
                            data_encoding::HEXLOWER.encode(&bytes)
                        };

                        let _ = sqlx::query!(
                            "INSERT INTO custom_theme_settings (id, theme, `key`, type, value) VALUES (?, ?, ?, ?, ?)",
                            id, active_theme, key, r#type, value_str
                        )
                        .execute(&state.db)
                        .await;
                    }
                }
            }
        }
    }

    // Use the centralized reload logic to refresh in-memory cache and re-calculate settings with defaults
    let _ = crate::reload_theme_at(state.clone(), &active_theme).await;

    Json(json!({ "custom_theme_settings": [] })).into_response()
}

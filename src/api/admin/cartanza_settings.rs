//! Admin API: Cartanza-specific settings.
//! 
//! Custom Cartanza e-commerce platform settings management.
//! 
//! # Endpoints
//! - `PUT /cartanzasettings` - Update Cartanza settings

use axum::{
    routing::{put},
    Router,
    response::{Json, IntoResponse},
    extract::{State},
};
use serde::{Deserialize};
use crate::models::{AppState};
use std::sync::Arc;
use serde_json::{json, Value};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/cartanzasettings", put(edit_cartanza_settings))
}

#[derive(Deserialize)]
struct SettingsUpdate {
    settings: Vec<SettingUpdateItem>,
}

#[derive(Deserialize)]
struct SettingUpdateItem {
    key: String,
    value: Option<Value>,
}

async fn edit_cartanza_settings(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SettingsUpdate>,
) -> impl IntoResponse {
    for item in payload.settings {
        let value_str = match item.value {
            Some(Value::String(s)) => Some(s),
            Some(Value::Bool(b)) => Some(b.to_string()),
            Some(Value::Number(n)) => Some(n.to_string()),
            Some(Value::Null) => None,
            Some(other) => Some(other.to_string()),
            None => None,
        };

        // Try updating settings table first (core table)
        let settings_result = sqlx::query!(
            "UPDATE settings SET value = ? WHERE `key` = ?",
            value_str,
            &item.key
        )
        .execute(&state.db)
        .await;

        match settings_result {
            Ok(res) if res.rows_affected() > 0 => {
                // Successfully updated in settings table
                continue;
            },
            Err(e) => {
                tracing::error!("Failed to update setting {} in settings table: {:?}", item.key, e);
            },
            _ => {
                // Not found in settings table, try cartanza_settings
            }
        }

        // Update cartanza_settings table
        let cartanza_result = sqlx::query!(
            "UPDATE cartanza_settings SET value = ? WHERE `key` = ?",
            value_str,
            &item.key
        )
        .execute(&state.db)
        .await;

        match cartanza_result {
            Ok(res) if res.rows_affected() == 0 => {
                // Record doesn't exist in either, insert into cartanza_settings
                let _ = sqlx::query!(
                    "INSERT INTO cartanza_settings (`key`, value, `group`, `type`) VALUES (?, ?, 'commerce', 'string')",
                    item.key,
                    value_str
                )
                .execute(&state.db)
                .await;
            },
            Err(e) => {
                tracing::error!("Failed to update cartanza_setting {}: {:?}", item.key, e);
            },
            _ => {}
        }
    }

    // After update, reload the settings cache
    if let Err(e) = state.settings.load_settings().await {
        tracing::error!("Failed to reload settings cache: {:?}", e);
    }

    Json(json!({ "status": "success" }))
}

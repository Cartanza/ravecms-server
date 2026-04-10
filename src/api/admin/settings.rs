//! Admin API: Settings management.
//! 
//! CRUD operations for site settings (grouped by category).
//! 
//! # Endpoints
//! - `GET /settings` - Browse settings (optionally filtered by group)
//! - `PUT /settings` - Update settings

use axum::{
    routing::{get, put},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Query},
    Extension,
};
use serde::{Deserialize};
use serde_json::{json, Value};
use crate::models::{AppState, Setting, ActionEvent};
use crate::services::action_helpers;
use crate::api::admin::middleware::AdminAuthContext;
use std::sync::Arc;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/settings", get(browse_settings))
        .route("/settings/", get(browse_settings))
        .route("/settings", put(edit_settings))
        .route("/settings/", put(edit_settings))
}

#[derive(Deserialize)]
struct SettingsQuery {
    group: Option<String>,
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

async fn browse_settings(
    State(state): State<Arc<AppState>>,
    Query(query): Query<SettingsQuery>,
) -> impl IntoResponse {
    let settings = if let Some(group) = query.group {
        sqlx::query_as!(
            Setting,
            r#"
            SELECT id, `group`, `key`, value, type, flags
            FROM settings
            WHERE `group` = ?
            "#,
            group
        )
        .fetch_all(&state.db)
        .await
    } else {
        sqlx::query_as!(
            Setting,
            r#"
            SELECT id, `group`, `key`, value, type, flags
            FROM settings
            "#
        )
        .fetch_all(&state.db)
        .await
    };

    match settings {
        Ok(s) => Json(json!({ "settings": s })).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch settings: {:?}", e);
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn edit_settings(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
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

        tracing::info!("Updating setting '{}' to {:?}", item.key, value_str);
        let now = chrono::Utc::now().naive_utc();
        let result = sqlx::query!(
            "UPDATE settings SET value = ?, updated_at = ?, updated_by = '1' WHERE `key` = ?",
            value_str,
            now,
            item.key
        )
        .execute(&state.db)
        .await;

        if let Ok(_) = result {
            // Record action for each setting changed
            let (actor_id, actor_type) = auth.actor();
            let _ = action_helpers::record_settings_action(
                &state.db,
                &item.key,
                &actor_id,
                actor_type,
                ActionEvent::Edited,
            ).await;
        } else if let Err(e) = result {
            tracing::error!("Failed to update setting {}: {:?}", item.key, e);
        }
    }

    // After update, we should probably reload the settings cache
    if let Err(e) = state.settings.load_settings().await {
        tracing::error!("Failed to reload settings cache: {:?}", e);
    }

    // Ghost expects the full list of settings back after edit (or at least the ones in the same group)
    // For now, let's just return all settings
    let all_settings = sqlx::query_as!(
        Setting,
        r#"
        SELECT id, `group`, `key`, value, type, flags
        FROM settings
        "#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    Json(json!({ "settings": all_settings }))
}

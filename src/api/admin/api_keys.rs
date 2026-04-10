//! Admin API: API Keys management.
//! 
//! CRUD operations for individual API keys.

use axum::{
    routing::{get, post, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path},
    Extension,
    debug_handler,
};
use serde_json::{json};
use crate::models::AppState;
use std::sync::Arc;
use serde::Deserialize;
use uuid::Uuid;
use chrono::Utc;
use axum::http::StatusCode;
use crate::api::admin::middleware::AdminAuthContext;

use hex;
use rand::{thread_rng, RngCore};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/keys", get(browse_keys))
        .route("/keys", post(add_key))
        .route("/keys/{id}", delete(destroy_key))
}


async fn browse_keys(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let keys = sqlx::query!(
        r#"
        SELECT k.*, i.name as integration_name
        FROM api_keys k
        LEFT JOIN integrations i ON k.integration_id = i.id
        ORDER BY k.created_at DESC
        "#
    )
    .fetch_all(&state.db)
    .await;

    match keys {
        Ok(keys) => {
            let list: Vec<serde_json::Value> = keys.into_iter().map(|r| {
                json!({
                    "id": r.id,
                    "type": r.r#type,
                    "secret": r.secret,
                    "integration_id": r.integration_id,
                    "integration_name": r.integration_name,
                    "created_at": r.created_at,
                })
            }).collect();
            Json(json!({ "keys": list }))
        },
        Err(e) => {
            tracing::error!("Database error fetching keys: {}", e);
            Json(json!({ "keys": [] }))
        }
    }
}

#[derive(Deserialize)]
struct AddKeyInput {
    r#type: String, // 'admin' or 'content'
    name: Option<String>,
    role_id: Option<String>,
}

#[debug_handler]
async fn add_key(
    Extension(auth): Extension<AdminAuthContext>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<AddKeyInput>,
) -> impl IntoResponse {
    let now = Utc::now().naive_utc();
    let id = Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
    
    // Generate secret
    let secret = if payload.r#type == "admin" {
        let mut bytes = [0u8; 32];
        thread_rng().fill_bytes(&mut bytes);
        hex::encode(bytes)
    } else {
        let mut bytes = [0u8; 13];
        thread_rng().fill_bytes(&mut bytes);
        hex::encode(bytes)
    };

    // Use provided name or default
    let integration_name = payload.name.clone().unwrap_or_else(|| "Custom Integration".to_string());
    let integration_slug = slugify(&integration_name);

    // Check if integration already exists with this slug (read-only, outside tx)
    let existing_integration_id = sqlx::query_scalar::<_, String>(
        "SELECT id FROM integrations WHERE slug = ?"
    )
    .bind(&integration_slug)
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    let is_new_integration = existing_integration_id.is_none();

    // --- Transaction: integration creation + API key insertion ---
    let tx_result: Result<String, Box<dyn std::error::Error + Send + Sync>> = async {
        let mut tx = state.db.begin().await?;

        let integration_id = match existing_integration_id {
            Some(id) => id,
            None => {
                let new_int_id = Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
                sqlx::query(
                    "INSERT INTO integrations (id, name, slug, type, created_at, created_by) VALUES (?, ?, ?, 'internal', ?, ?)"
                )
                .bind(&new_int_id)
                .bind(&integration_name)
                .bind(&integration_slug)
                .bind(now)
                .bind("1")
                .execute(&mut *tx)
                .await?;
                new_int_id
            }
        };

        sqlx::query(
            "INSERT INTO api_keys (id, type, secret, integration_id, role_id, created_at, created_by) VALUES (?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(&id)
        .bind(&payload.r#type)
        .bind(&secret)
        .bind(&integration_id)
        .bind(&payload.role_id)
        .bind(now)
        .bind("1")
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(integration_id)
    }.await;

    match tx_result {
        Ok(integration_id) => {
            let (actor_id, actor_type) = auth.actor();
            
            // Log Key creation
            let _ = crate::services::action_helpers::record_api_key_action(
                &state.db,
                &id,
                &actor_id,
                actor_type.clone(),
                crate::models::ActionEvent::Added,
                payload.name.as_deref(),
            ).await;

            // If it was a new integration...
            if is_new_integration {
                let _ = crate::services::action_helpers::record_integration_action(
                    &state.db,
                    &integration_id,
                    &actor_id,
                    actor_type,
                    crate::models::ActionEvent::Added,
                    Some(&integration_name),
                ).await;
            }

            tracing::info!(key_id = %id, key_type = %payload.r#type, integration = %integration_name, "API key created");

            (StatusCode::CREATED, Json(json!({ 
                "key": {
                    "id": id,
                    "type": payload.r#type,
                    "secret": secret,
                    "created_at": now
                }
            }))).into_response()
        },
        Err(e) => {
            tracing::error!(error = %e, "Failed to create API key");
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Database error"}] }))).into_response()
        }
    }
}

async fn destroy_key(
    Extension(auth): Extension<AdminAuthContext>,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let result = sqlx::query("DELETE FROM api_keys WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await;

    match result {
        Ok(_) => {
            let (actor_id, actor_type) = auth.actor();
            let _ = crate::services::action_helpers::record_api_key_action(
                &state.db,
                &id,
                &actor_id,
                actor_type,
                crate::models::ActionEvent::Deleted,
                None,
            ).await;

            StatusCode::NO_CONTENT.into_response()
        },
        Err(e) => {
            tracing::error!("Database error deleting key: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

fn slugify(text: &str) -> String {
    let mut result = String::new();
    let mut last_was_dash = false;

    for c in text.chars() {
        if c.is_alphanumeric() {
            result.push(c.to_ascii_lowercase());
            last_was_dash = false;
        } else if !result.is_empty() && !last_was_dash {
            result.push('-');
            last_was_dash = true;
        }
    }

    result.trim_matches('-').to_string()
}

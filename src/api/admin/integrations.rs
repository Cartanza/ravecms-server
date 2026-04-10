//! Admin API: Integrations management.
//! 
//! CRUD operations for third-party integrations (generates API keys).
//! 
//! # Endpoints
//! - `GET /integrations` - List integrations
//! - `POST /integrations` - Create integration
//! - `GET /integrations/{id}` - Get integration
//! - `PUT /integrations/{id}` - Update integration
//! - `DELETE /integrations/{id}` - Delete integration

use axum::{
    routing::{get, post, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path},
};
use serde_json::{json};
use crate::models::AppState;
use std::sync::Arc;
use serde::Deserialize;
use uuid::Uuid;
use chrono::Utc;
use axum::http::StatusCode;
use hex;
use rand::{thread_rng, RngCore};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/integrations", get(browse_integrations))
        .route("/integrations", post(add_integration))
        .route("/integrations/{id}", get(read_integration))
        .route("/integrations/{id}", put(edit_integration))
        .route("/integrations/{id}", delete(destroy_integration))
}

async fn browse_integrations(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let integrations = sqlx::query_as::<_, crate::models::Integration>("SELECT id, type, name, slug, icon_image, description, created_at, updated_at FROM integrations")
        .fetch_all(&state.db)
        .await;

    match integrations {
        Ok(integrations) => Json(json!({ "integrations": integrations })),
        Err(_) => Json(json!({ "integrations": [] })),
    }
}

async fn read_integration(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let integration = sqlx::query_as::<_, crate::models::Integration>("SELECT id, type, name, slug, icon_image, description, created_at, updated_at FROM integrations WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.db)
        .await;

    match integration {
        Ok(Some(integration)) => Json(json!({ "integrations": [integration] })),
        Ok(None) => Json(json!({ "integrations": [] })),
        Err(_) => Json(json!({ "integrations": [] })),
    }
}

#[derive(Deserialize)]
struct IntegrationInput {
    name: String,
    description: Option<String>,
    r#type: Option<String>,
}

#[derive(Deserialize)]
struct IntegrationPayload {
    integrations: Vec<IntegrationInput>,
}

async fn add_integration(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<IntegrationPayload>,
) -> impl IntoResponse {
    if payload.integrations.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.integrations[0];
    let integration_id = Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
    let slug = input.name.to_lowercase().replace(" ", "-");
    let now = Utc::now().naive_utc();
    let r#type = input.r#type.clone().unwrap_or_else(|| "custom".to_string());

    let mut tx = match state.db.begin().await {
        Ok(t) => t,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Transaction error: {}", e)}] }))).into_response(),
    };

    let result = sqlx::query!(
        "INSERT INTO integrations (id, name, slug, description, type, created_at, created_by) VALUES (?, ?, ?, ?, ?, ?, ?)",
        integration_id, input.name, slug, input.description, r#type, now, "1"
    )
    .execute(&mut *tx)
    .await;

    if let Err(e) = result {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error inserting integration: {}", e)}] }))).into_response();
    }

    // Generate Content API key
    let mut content_secret = [0u8; 13];
    thread_rng().fill_bytes(&mut content_secret);
    let content_secret_hex = hex::encode(content_secret);
    let content_key_id = Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();

    let _ = sqlx::query!(
        "INSERT INTO api_keys (id, type, secret, integration_id, created_at, created_by) VALUES (?, 'content', ?, ?, ?, ?)",
        content_key_id, content_secret_hex, integration_id, now, "1"
    )
    .execute(&mut *tx)
    .await;

    // Generate Admin API key
    let mut admin_secret = [0u8; 32];
    thread_rng().fill_bytes(&mut admin_secret);
    let admin_secret_hex = hex::encode(admin_secret);
    let admin_key_id = Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();

    let _ = sqlx::query!(
        "INSERT INTO api_keys (id, type, secret, integration_id, created_at, created_by) VALUES (?, 'admin', ?, ?, ?, ?)",
        admin_key_id, admin_secret_hex, integration_id, now, "1"
    )
    .execute(&mut *tx)
    .await;

    if let Err(e) = tx.commit().await {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Commit error: {}", e)}] }))).into_response();
    }

    let integration = sqlx::query_as::<_, crate::models::Integration>("SELECT * FROM integrations WHERE id = ?")
        .bind(&integration_id)
        .fetch_one(&state.db)
        .await;
    
    match integration {
        Ok(i) => (StatusCode::CREATED, Json(json!({ "integrations": [i] }))).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch created integration"}] }))).into_response(),
    }
}

async fn edit_integration(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<IntegrationPayload>,
) -> impl IntoResponse {
    if payload.integrations.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.integrations[0];
    let now = Utc::now().naive_utc();

    let result = sqlx::query!(
        "UPDATE integrations SET name = ?, description = ?, updated_at = ? WHERE id = ?",
        input.name, input.description, now, id
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            let integration = sqlx::query_as::<_, crate::models::Integration>("SELECT * FROM integrations WHERE id = ?")
                .bind(&id)
                .fetch_one(&state.db)
                .await;
            
            match integration {
                Ok(i) => Json(json!({ "integrations": [i] })).into_response(),
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch updated integration"}] }))).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

async fn destroy_integration(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let result = sqlx::query("DELETE FROM integrations WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await;

    match result {
        Ok(_) => axum::http::StatusCode::NO_CONTENT.into_response(),
        Err(_) => axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

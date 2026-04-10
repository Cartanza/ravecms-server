//! Admin API: Webhooks management.
//! 
//! CRUD operations for webhooks (event notifications to external services).
//! 
//! # Endpoints
//! - `GET /webhooks` - List webhooks
//! - `POST /webhooks` - Create webhook
//! - `PUT /webhooks/{id}` - Update webhook
//! - `DELETE /webhooks/{id}` - Delete webhook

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

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/webhooks", get(browse_webhooks))
        .route("/webhooks", post(add_webhook))
        .route("/webhooks/{id}", put(edit_webhook))
        .route("/webhooks/{id}", delete(destroy_webhook))
}

async fn browse_webhooks(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let webhooks = sqlx::query_as::<_, crate::models::Webhook>("SELECT id, event, target_url, name, secret, api_version, integration_id, created_at, updated_at FROM webhooks")
        .fetch_all(&state.db)
        .await;

    match webhooks {
        Ok(webhooks) => Json(json!({ "webhooks": webhooks })),
        Err(_) => Json(json!({ "webhooks": [] })),
    }
}

#[derive(Deserialize)]
struct WebhookInput {
    event: String,
    target_url: String,
    name: Option<String>,
    secret: Option<String>,
    integration_id: String,
}

#[derive(Deserialize)]
struct WebhookPayload {
    webhooks: Vec<WebhookInput>,
}

async fn add_webhook(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<WebhookPayload>,
) -> impl IntoResponse {
    if payload.webhooks.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.webhooks[0];
    let id = Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
    let now = Utc::now().naive_utc();

    let result = sqlx::query!(
        "INSERT INTO webhooks (id, event, target_url, name, secret, integration_id, created_at, created_by) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        id, input.event, input.target_url, input.name, input.secret, input.integration_id, now, "1"
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            let webhook = sqlx::query_as::<_, crate::models::Webhook>("SELECT id, event, target_url, name, secret, api_version, integration_id, created_at, updated_at FROM webhooks WHERE id = ?")
                .bind(&id)
                .fetch_one(&state.db)
                .await;
            
            match webhook {
                Ok(w) => (StatusCode::CREATED, Json(json!({ "webhooks": [w] }))).into_response(),
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch created webhook"}] }))).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

async fn edit_webhook(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<WebhookPayload>,
) -> impl IntoResponse {
    if payload.webhooks.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.webhooks[0];
    let now = Utc::now().naive_utc();

    let result = sqlx::query!(
        "UPDATE webhooks SET event = ?, target_url = ?, name = ?, secret = ?, integration_id = ?, updated_at = ? WHERE id = ?",
        input.event, input.target_url, input.name, input.secret, input.integration_id, now, id
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            let webhook = sqlx::query_as::<_, crate::models::Webhook>("SELECT id, event, target_url, name, secret, api_version, integration_id, created_at, updated_at FROM webhooks WHERE id = ?")
                .bind(&id)
                .fetch_one(&state.db)
                .await;
            
            match webhook {
                Ok(w) => Json(json!({ "webhooks": [w] })).into_response(),
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch updated webhook"}] }))).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

async fn destroy_webhook(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let result = sqlx::query("DELETE FROM webhooks WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await;

    match result {
        Ok(_) => axum::http::StatusCode::NO_CONTENT.into_response(),
        Err(_) => axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

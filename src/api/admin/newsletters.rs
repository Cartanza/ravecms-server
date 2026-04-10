//! Admin API: Newsletters management.
//! 
//! CRUD operations for email newsletters.
//! 
//! # Endpoints
//! - `GET /newsletters` - List newsletters
//! - `POST /newsletters` - Create newsletter
//! - `GET /newsletters/{id}` - Get newsletter
//! - `PUT /newsletters/{id}` - Update newsletter

use axum::{
    routing::{get, post, put},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path},
};
use serde_json::{json};
use crate::models::AppState;
use crate::services::newsletter_service::AdminNewsletterService;
use std::sync::Arc;
use serde::Deserialize;
use axum::http::StatusCode;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/newsletters", get(browse_newsletters))
        .route("/newsletters", post(add_newsletter))
        .route("/newsletters/{id}", get(read_newsletter))
        .route("/newsletters/{id}", put(edit_newsletter))
}

async fn browse_newsletters(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let newsletter_service = AdminNewsletterService::new(state.db.clone());
    
    let newsletters = match newsletter_service.get_all_newsletters().await {
        Ok(n) => n,
        Err(_) => vec![],
    };

    Json(json!({ "newsletters": newsletters }))
}

async fn read_newsletter(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let newsletter_service = AdminNewsletterService::new(state.db.clone());
    
    match newsletter_service.get_newsletter_by_id_raw(&id).await {
        Ok(Some(n)) => Json(json!({ "newsletters": [n] })),
        Ok(None) => Json(json!({ "newsletters": [] })),
        Err(_) => Json(json!({ "newsletters": [] })),
    }
}

#[derive(Deserialize)]
struct NewsletterInput {
    name: String,
    description: Option<String>,
    status: Option<String>,
    slug: Option<String>,
}

#[derive(Deserialize)]
struct NewsletterPayload {
    newsletters: Vec<NewsletterInput>,
}

async fn add_newsletter(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<NewsletterPayload>,
) -> impl IntoResponse {
    if payload.newsletters.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.newsletters[0];
    let newsletter_service = AdminNewsletterService::new(state.db.clone());
    
    let slug = input.slug.clone().unwrap_or_else(|| input.name.to_lowercase().replace(" ", "-"));
    let status = input.status.clone().unwrap_or_else(|| "active".to_string());
    
    match newsletter_service.create_newsletter_simple(input.name.clone(), input.description.clone(), &status, slug).await {
        Ok(id) => {
            let newsletter = newsletter_service.get_newsletter_by_id_raw(&id).await;
            match newsletter {
                Ok(Some(n)) => (StatusCode::CREATED, Json(json!({ "newsletters": [n] }))).into_response(),
                _ => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch created newsletter"}] }))).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

async fn edit_newsletter(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<NewsletterPayload>,
) -> impl IntoResponse {
    if payload.newsletters.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.newsletters[0];
    let newsletter_service = AdminNewsletterService::new(state.db.clone());
    
    let status = input.status.clone().unwrap_or_else(|| "active".to_string());
    
    match newsletter_service.update_newsletter_simple(&id, input.name.clone(), input.description.clone(), &status).await {
        Ok(_) => {
            let newsletter = newsletter_service.get_newsletter_by_id_raw(&id).await;
            match newsletter {
                Ok(Some(n)) => Json(json!({ "newsletters": [n] })).into_response(),
                _ => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch updated newsletter"}] }))).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

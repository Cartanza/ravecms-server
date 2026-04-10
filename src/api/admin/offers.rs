//! Admin API: Offers management.
//! 
//! CRUD operations for subscription discount offers.
//! 
//! # Endpoints
//! - `GET /offers` - List offers
//! - `POST /offers` - Create offer
//! - `GET /offers/{id}` - Get offer
//! - `PUT /offers/{id}` - Update offer

use axum::{
    routing::{get, post, put},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path},
    Extension,
};
use serde_json::{json};
use crate::models::AppState;
use std::sync::Arc;
use serde::Deserialize;
use uuid::Uuid;
use chrono::Utc;
use axum::http::StatusCode;
use crate::api::admin::middleware::AdminAuthContext;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/offers", get(browse_offers))
        .route("/offers", post(add_offer))
        .route("/offers/{id}", get(read_offer))
        .route("/offers/{id}", put(edit_offer))
}

async fn browse_offers(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let offers = sqlx::query_as::<_, crate::models::Offer>("SELECT * FROM offers ORDER BY created_at DESC")
        .fetch_all(&state.db)
        .await;

    match offers {
        Ok(offers) => Json(json!({ "offers": offers })),
        Err(_) => Json(json!({ "offers": [] })),
    }
}

async fn read_offer(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let offer = sqlx::query_as::<_, crate::models::Offer>("SELECT * FROM offers WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.db)
        .await;

    match offer {
        Ok(Some(offer)) => Json(json!({ "offers": [offer] })),
        Ok(None) => Json(json!({ "offers": [] })),
        Err(_) => Json(json!({ "offers": [] })),
    }
}

#[derive(Deserialize)]
struct OfferInput {
    name: String,
    code: String,
    product_id: String,
    discount_type: String,
    discount_amount: i32,
    interval: String,
    duration: String,
    #[serde(default)]
    duration_in_months: Option<i32>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    portal_title: Option<String>,
    #[serde(default)]
    portal_description: Option<String>,
    #[serde(default)]
    active: Option<bool>,
}

#[derive(Deserialize)]
struct OfferPayload {
    offers: Vec<OfferInput>,
}

async fn add_offer(
    Extension(auth): Extension<AdminAuthContext>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<OfferPayload>,
) -> impl IntoResponse {
    if payload.offers.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.offers[0];
    let id = Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
    let now = Utc::now().naive_utc();
    let active = input.active.unwrap_or(true);
    let active_int: i8 = if active { 1 } else { 0 };

    let result = sqlx::query!(
        "INSERT INTO offers (id, active, name, code, product_id, discount_type, discount_amount, `interval`, currency, duration, duration_in_months, portal_title, portal_description, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id, active_int, input.name, input.code, input.product_id, input.discount_type, input.discount_amount, input.interval, input.currency, input.duration, input.duration_in_months, input.portal_title, input.portal_description, now, now
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            let (actor_id, actor_type) = auth.actor();
            let _ = crate::services::action_helpers::record_offer_action(
                &state.db,
                &id,
                &actor_id,
                actor_type,
                crate::models::ActionEvent::Added,
                Some(&input.name),
            ).await;

            let offer = sqlx::query_as::<_, crate::models::Offer>("SELECT * FROM offers WHERE id = ?")
                .bind(&id)
                .fetch_one(&state.db)
                .await;
            
            match offer {
                Ok(o) => (StatusCode::CREATED, Json(json!({ "offers": [o] }))).into_response(),
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch created offer"}] }))).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

async fn edit_offer(
    Extension(auth): Extension<AdminAuthContext>,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<OfferPayload>,
) -> impl IntoResponse {
    if payload.offers.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.offers[0];
    let now = Utc::now().naive_utc();

    // If active is provided, update it too
    let active = input.active.unwrap_or(true);
    let active_int: i8 = if active { 1 } else { 0 };

    let result = sqlx::query!(
        "UPDATE offers SET active = ?, name = ?, code = ?, product_id = ?, discount_type = ?, discount_amount = ?, `interval` = ?, currency = ?, duration = ?, duration_in_months = ?, portal_title = ?, portal_description = ?, updated_at = ? WHERE id = ?",
        active_int, input.name, input.code, input.product_id, input.discount_type, input.discount_amount, input.interval, input.currency, input.duration, input.duration_in_months, input.portal_title, input.portal_description, now, id
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            let (actor_id, actor_type) = auth.actor();
            let _ = crate::services::action_helpers::record_offer_action(
                &state.db,
                &id,
                &actor_id,
                actor_type,
                crate::models::ActionEvent::Edited,
                Some(&input.name),
            ).await;
            let offer = sqlx::query_as::<_, crate::models::Offer>("SELECT * FROM offers WHERE id = ?")
                .bind(&id)
                .fetch_one(&state.db)
                .await;
            
            match offer {
                Ok(o) => Json(json!({ "offers": [o] })).into_response(),
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch updated offer"}] }))).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

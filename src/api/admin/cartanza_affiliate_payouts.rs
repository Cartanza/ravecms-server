//! Admin API: Cartanza Affiliate Payouts management.
//! 
//! Admin endpoints for managing affiliate payouts.

use axum::{
    routing::{get, post, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path, Query},
    http::StatusCode,
};
use serde::{Deserialize};
use serde_json::{json};
use crate::models::{AppState, CartanzaAffiliatePayout};
use std::sync::Arc;
use crate::api::common::GhostParams;
use uuid::Uuid;
use chrono::Utc;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/cartanzaaffiliates/{id}/payouts", get(browse_payouts))
        .route("/cartanzaaffiliates/{id}/payouts/", get(browse_payouts))
        .route("/cartanzaaffiliates/{id}/payouts", post(add_payout))
        .route("/cartanzaaffiliates/{id}/payouts/", post(add_payout))
        .route("/cartanzaaffiliatepayouts/{id}", get(read_payout))
        .route("/cartanzaaffiliatepayouts/{id}/", get(read_payout))
        .route("/cartanzaaffiliatepayouts/{id}", put(edit_payout))
        .route("/cartanzaaffiliatepayouts/{id}/", put(edit_payout))
        .route("/cartanzaaffiliatepayouts/{id}", delete(destroy_payout))
}

async fn browse_payouts(
    State(state): State<Arc<AppState>>,
    Path(affiliate_id): Path<String>,
    Query(params): Query<GhostParams>,
) -> impl IntoResponse {
    let limit = params.get_limit();
    let offset = params.get_offset();

    let payouts = sqlx::query_as!(
        CartanzaAffiliatePayout,
        r#"
        SELECT id as "id!", affiliates_id as "affiliates_id!", amount, status, created_at, payment_method, notes
        FROM cartanza_affiliate_payouts
        WHERE affiliates_id = ?
        ORDER BY created_at DESC
        LIMIT ? OFFSET ?
        "#,
        affiliate_id,
        limit,
        offset
    )
    .fetch_all(&state.db)
    .await;

    match payouts {
        Ok(p) => Json(json!({ "cartanzaaffiliatepayouts": p })).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch payouts: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn read_payout(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let payout = sqlx::query_as!(
        CartanzaAffiliatePayout,
        r#"
        SELECT id as "id!", affiliates_id as "affiliates_id!", amount, status, created_at, payment_method, notes
        FROM cartanza_affiliate_payouts
        WHERE id = ?
        LIMIT 1
        "#,
        id
    )
    .fetch_optional(&state.db)
    .await;

    match payout {
        Ok(Some(p)) => Json(json!({ "cartanzaaffiliatepayouts": vec![p] })).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Payout not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch payout: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

#[derive(Deserialize)]
struct PayoutCreatePayload {
    cartanzaaffiliatepayouts: Vec<PayoutInput>,
}

#[derive(Deserialize)]
struct PayoutInput {
    amount: Option<i32>,
    payment_method: Option<String>,
    notes: Option<String>,
    status: Option<String>,
}

async fn add_payout(
    State(state): State<Arc<AppState>>,
    Path(affiliate_id): Path<String>,
    Json(payload): Json<PayoutCreatePayload>,
) -> impl IntoResponse {
    if payload.cartanzaaffiliatepayouts.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No payout data provided"}] }))).into_response();
    }

    let input = &payload.cartanzaaffiliatepayouts[0];
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().naive_utc();
    let status = input.status.clone().unwrap_or_else(|| "pending".to_string());

    let result = sqlx::query!(
        r#"
        INSERT INTO cartanza_affiliate_payouts (id, affiliates_id, amount, payment_method, notes, status, created_at)
        VALUES (?, ?, ?, ?, ?, ?, ?)
        "#,
        id,
        affiliate_id,
        input.amount,
        input.payment_method,
        input.notes,
        status,
        now
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            let p = sqlx::query_as!(
                CartanzaAffiliatePayout,
                r#"
                SELECT id as "id!", affiliates_id as "affiliates_id!", amount, status, created_at, payment_method, notes
                FROM cartanza_affiliate_payouts
                WHERE id = ?
                "#,
                id
            )
            .fetch_one(&state.db)
            .await;

            match p {
                Ok(payout) => (StatusCode::CREATED, Json(json!({ "cartanzaaffiliatepayouts": vec![payout] }))).into_response(),
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response(),
            }
        }
        Err(e) => {
            tracing::error!("Failed to create payout: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn edit_payout(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<PayoutCreatePayload>,
) -> impl IntoResponse {
    if payload.cartanzaaffiliatepayouts.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No payout data provided"}] }))).into_response();
    }

    let input = &payload.cartanzaaffiliatepayouts[0];

    let result = sqlx::query!(
        r#"
        UPDATE cartanza_affiliate_payouts
        SET amount = COALESCE(?, amount),
            payment_method = COALESCE(?, payment_method),
            notes = COALESCE(?, notes),
            status = COALESCE(?, status)
        WHERE id = ?
        "#,
        input.amount,
        input.payment_method,
        input.notes,
        input.status,
        id
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            let p = sqlx::query_as!(
                CartanzaAffiliatePayout,
                r#"
                SELECT id as "id!", affiliates_id as "affiliates_id!", amount, status, created_at, payment_method, notes
                FROM cartanza_affiliate_payouts
                WHERE id = ?
                "#,
                id
            )
            .fetch_one(&state.db)
            .await;

            match p {
                Ok(payout) => Json(json!({ "cartanzaaffiliatepayouts": vec![payout] })).into_response(),
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response(),
            }
        }
        Err(e) => {
            tracing::error!("Failed to update payout: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn destroy_payout(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let result = sqlx::query!("DELETE FROM cartanza_affiliate_payouts WHERE id = ?", id)
        .execute(&state.db)
        .await;

    match result {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => {
            tracing::error!("Failed to delete payout: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

//! Public API: Cartanza Affiliate tracking.
//! 
//! Public endpoints for affiliate click and conversion tracking.

use crate::models::{AppState, CartanzaAffiliate, CartanzaAffiliateClick, CartanzaAffiliateConversion};
use axum::{
    routing::post,
    Router,
    response::{Json, IntoResponse},
    extract::State,
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;
use chrono::Utc;

pub fn routes() -> Router<Arc<AppState>> {
    // Only click tracking is public; affiliate conversions must only be recorded
    // server-side from verified payment webhooks or authenticated admin endpoints.
    Router::new()
        .route("/cartanzaaffiliates/add_click", post(add_click))
}

fn generate_id() -> String {
    Uuid::new_v4().to_string()
}

#[derive(Deserialize)]
pub struct ClickInput {
    affiliate_code: String,
    ip_address: Option<String>,
    user_agent: Option<String>,
    referrer_url: Option<String>,
}

#[derive(Deserialize)]
pub struct ClickPayload {
    cartanzaaffiliateclicks: Vec<ClickInput>,
}


async fn add_click(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ClickPayload>,
) -> impl IntoResponse {
    if payload.cartanzaaffiliateclicks.is_empty() {
        return (axum::http::StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No click data provided"}] }))).into_response();
    }

    let input = &payload.cartanzaaffiliateclicks[0];

    // Look up affiliate by code
    let affiliate = sqlx::query_as::<_, CartanzaAffiliate>(
        "SELECT id as id, member_id, affiliate_code, payment_method, payment_details, social_media_links, commission_rate, status, terms_agreed, created_at, updated_at, discounts_id FROM cartanza_affiliates WHERE affiliate_code = ?"
    )
    .bind(&input.affiliate_code)
    .fetch_optional(&state.db)
    .await;

    let affiliate = match affiliate {
        Ok(Some(a)) => a,
        Ok(None) => return (axum::http::StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Affiliate not found"}] }))).into_response(),
        Err(e) => return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    };

    let id = generate_id();
    let now = Utc::now().naive_utc();

    let result = sqlx::query!(
        "INSERT INTO cartanza_affiliate_clicks (id, affiliates_id, ip_address, user_agent, referrer_url, created_at) VALUES (?, ?, ?, ?, ?, ?)",
        id,
        affiliate.id,
        input.ip_address,
        input.user_agent,
        input.referrer_url,
        now
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            let click = sqlx::query_as::<_, CartanzaAffiliateClick>(
                "SELECT id, affiliates_id, ip_address, user_agent, referrer_url, created_at FROM cartanza_affiliate_clicks WHERE id = ?"
            )
            .bind(&id)
            .fetch_one(&state.db)
            .await;

            match click {
                Ok(c) => (axum::http::StatusCode::CREATED, Json(json!({ "cartanzaaffiliateclicks": vec![c] }))).into_response(),
                Err(e) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Failed to fetch click: {}", e)}] }))).into_response(),
            }
        }
        Err(e) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Failed to create click: {}", e)}] }))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct ConversionInput {
    affiliate_code: String,
    orders_id: Option<String>,
    member_id: Option<String>,
    commission_amount: Option<i32>,
    status: Option<String>,
}

#[derive(Deserialize)]
pub struct ConversionPayload {
    cartanzaaffiliateconversions: Vec<ConversionInput>,
}

async fn add_conversion(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ConversionPayload>,
) -> impl IntoResponse {
    if payload.cartanzaaffiliateconversions.is_empty() {
        return (axum::http::StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No conversion data provided"}] }))).into_response();
    }

    let input = &payload.cartanzaaffiliateconversions[0];

    // Look up affiliate by code
    let affiliate = sqlx::query_as::<_, CartanzaAffiliate>(
        "SELECT id as id, member_id, affiliate_code, payment_method, payment_details, social_media_links, commission_rate, status, terms_agreed, created_at, updated_at, discounts_id FROM cartanza_affiliates WHERE affiliate_code = ?"
    )
    .bind(&input.affiliate_code)
    .fetch_optional(&state.db)
    .await;

    let affiliate = match affiliate {
        Ok(Some(a)) => a,
        Ok(None) => return (axum::http::StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Affiliate not found"}] }))).into_response(),
        Err(e) => return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    };

    let id = generate_id();
    let now = Utc::now().naive_utc();
    let status = input.status.clone().unwrap_or_else(|| "approved".to_string());

    let result = sqlx::query!(
        "INSERT INTO cartanza_affiliate_conversions (id, affiliates_id, orders_id, member_id, commission_amount, status, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        id,
        affiliate.id,
        input.orders_id,
        input.member_id,
        input.commission_amount,
        status,
        now
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            let conversion = sqlx::query_as::<_, CartanzaAffiliateConversion>(
                "SELECT id, affiliates_id, orders_id, member_id, commission_amount, status, created_at FROM cartanza_affiliate_conversions WHERE id = ?"
            )
            .bind(&id)
            .fetch_one(&state.db)
            .await;

            match conversion {
                Ok(c) => (axum::http::StatusCode::CREATED, Json(json!({ "cartanzaaffiliateconversions": vec![c] }))).into_response(),
                Err(e) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Failed to fetch conversion: {}", e)}] }))).into_response(),
            }
        }
        Err(e) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Failed to create conversion: {}", e)}] }))).into_response(),
    }
}

//! Admin API: Cartanza Affiliates management.
//! 
//! Custom Cartanza affiliate program management.
//! 
//! # Endpoints
//! - `GET /cartanzaaffiliates` - List affiliates
//! - `GET /cartanzaaffiliates/{id}` - Get affiliate
//! - `PUT /cartanzaaffiliates/{id}` - Update affiliate
//! - `DELETE /cartanzaaffiliates/{id}` - Delete affiliate

use axum::{
    routing::{get, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path},
};
use serde_json::{json};
use crate::models::AppState;
use crate::services::affiliate_service::{AffiliateInput as ServiceAffiliateInput, AffiliateService};
use std::sync::Arc;
use serde::Deserialize;
use axum::http::StatusCode;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/cartanzaaffiliates", get(browse_affiliates))
        .route("/cartanzaaffiliates/{id}", get(read_affiliate))
        .route("/cartanzaaffiliates/{id}", put(edit_affiliate))
        .route("/cartanzaaffiliates/{id}", delete(destroy_affiliate))
}

async fn browse_affiliates(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let affiliate_service = AffiliateService::new(state.db.clone());
    
    let affiliates = match affiliate_service.get_all_affiliates().await {
        Ok(a) => a,
        Err(_) => vec![],
    };

    Json(json!({ "cartanzaaffiliates": affiliates }))
}

async fn read_affiliate(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let affiliate_service = AffiliateService::new(state.db.clone());
    
    match affiliate_service.get_affiliate_by_id_raw(&id).await {
        Ok(Some(a)) => Json(json!({ "cartanzaaffiliates": [a] })).into_response(),
        Ok(None) => Json(json!({ "cartanzaaffiliates": [] })).into_response(),
        Err(_) => Json(json!({ "cartanzaaffiliates": [] })).into_response(),
    }
}

#[derive(Deserialize)]
struct AffiliateInput {
    affiliate_code: Option<String>,
    commission_rate: Option<i32>,
    status: Option<String>,
    payment_method: Option<String>,
    payment_details: Option<String>,
}

#[derive(Deserialize)]
struct AffiliatePayload {
    cartanzaaffiliates: Vec<AffiliateInput>,
}

async fn edit_affiliate(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<AffiliatePayload>,
) -> impl IntoResponse {
    if payload.cartanzaaffiliates.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.cartanzaaffiliates[0];
    let affiliate_service = AffiliateService::new(state.db.clone());
    
    let affiliate_input = ServiceAffiliateInput {
        member_id: None,
        affiliate_code: input.affiliate_code.clone(),
        commission_rate: input.commission_rate,
        status: input.status.clone(),
        payment_method: input.payment_method.clone(),
        payment_details: input.payment_details.clone(),
    };

    match affiliate_service.update_affiliate(&id, affiliate_input).await {
        Ok(affiliate) => Json(json!({ "cartanzaaffiliates": [affiliate] })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

async fn destroy_affiliate(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let affiliate_service = AffiliateService::new(state.db.clone());
    
    match affiliate_service.delete_affiliate(&id).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

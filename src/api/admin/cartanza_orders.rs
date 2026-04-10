//! Admin API: Cartanza Orders management.
//! 
//! Custom Cartanza e-commerce order operations.
//! 
//! # Endpoints
//! - `GET /cartanzaorders` - List orders
//! - `GET /cartanzaorders/{id}` - Get order
//! - `PUT /cartanzaorders/{id}` - Update order (status)
//! - `DELETE /cartanzaorders/{id}` - Delete/cancel order

use axum::{
    routing::{get, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path, Query},
    http::StatusCode,
};
use serde_json::{json};
use crate::models::AppState;
use crate::services::admin_order_service::AdminOrderService;
use std::sync::Arc;
use crate::api::common::GhostParams;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/cartanzaorders", get(browse_orders))
        .route("/cartanzaorders/{id}", get(read_order))
        .route("/cartanzaorders/{id}", put(edit_order))
        .route("/cartanzaorders/{id}", delete(destroy_order))
}

async fn browse_orders(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> impl IntoResponse {
    let limit = params.get_limit();
    let offset = params.get_offset();

    let service = AdminOrderService::new(state.db.clone());
    let orders = service.get_orders_api(limit, offset).await;

    match orders {
        Ok(o) => Json(json!({ "cartanzaorders": o })).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch orders: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn read_order(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let service = AdminOrderService::new(state.db.clone());
    let order = service.get_order_api(&id).await;

    match order {
        Ok(Some(o)) => Json(json!({ "cartanzaorders": vec![o] })).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Order not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch order: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn edit_order() -> impl IntoResponse {
    (StatusCode::NOT_IMPLEMENTED, Json(json!({ "errors": [{"message": "Not implemented"}] }))).into_response()
}

async fn destroy_order(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let service = AdminOrderService::new(state.db.clone());
    let result = service.delete_order(&id).await;

    match result {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => {
            tracing::error!("Failed to delete order: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

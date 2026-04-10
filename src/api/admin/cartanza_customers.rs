//! Admin API: Cartanza Customers management.
//! 
//! Custom Cartanza e-commerce customer management.
//! 
//! # Endpoints
//! - `GET /cartanzacustomers` - List customers
//! - `GET /cartanzacustomers/{id}` - Get customer
//! - `PUT /cartanzacustomers/{id}` - Update customer
//! - `DELETE /cartanzacustomers/{id}` - Delete customer

use axum::{
    routing::{get, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path, Query},
    http::StatusCode,
};
use serde_json::{json};
use crate::models::AppState;
use crate::services::customer_service::CustomerService;
use std::sync::Arc;
use crate::api::common::GhostParams;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/cartanzacustomers", get(browse_customers))
        .route("/cartanzacustomers/{id}", get(read_customer))
        .route("/cartanzacustomers/{id}", put(edit_customer))
        .route("/cartanzacustomers/{id}", delete(destroy_customer))
}

async fn browse_customers(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> impl IntoResponse {
    let customer_service = CustomerService::new(state.db.clone());
    
    let limit = params.get_limit() as i32;
    let offset = params.get_offset() as i32;

    let customers = match customer_service.get_customers_paginated(limit, offset).await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to fetch customers: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response();
        }
    };

    Json(json!({ "cartanzacustomers": customers })).into_response()
}

async fn read_customer(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let customer_service = CustomerService::new(state.db.clone());
    
    match customer_service.get_customer_by_id_raw(&id).await {
        Ok(Some(c)) => Json(json!({ "cartanzacustomers": vec![c] })).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Customer not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch customer: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn edit_customer() -> impl IntoResponse {
    (StatusCode::NOT_IMPLEMENTED, Json(json!({ "errors": [{"message": "Not implemented"}] }))).into_response()
}

async fn destroy_customer(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let customer_service = CustomerService::new(state.db.clone());
    
    match customer_service.delete_customer(&id).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => {
            tracing::error!("Failed to delete customer: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

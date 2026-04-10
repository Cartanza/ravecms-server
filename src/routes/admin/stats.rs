//! Admin stats route - Analytics dashboard.
//! 
//! Provides analytics and statistics data for the admin dashboard.

use crate::models::*;
use axum::{
    extract::State,
    response::Json,
};
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn order_by_month(
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    let stats = state.stats_service.get_order_by_month().await.unwrap_or_default();
    Json(json!({
        "stats": stats
    }))
}

pub async fn member_count(
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    Json(state.stats_service.get_member_counts().await.unwrap_or(json!({"stats": [], "meta": {"totals": {"free": 0, "paid": 0, "comped": 0}}})))
}

pub async fn customer_count(
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    Json(state.stats_service.get_customer_counts().await.unwrap_or(json!({"count": 0, "meta": {"totals": {"member": 0, "guest": 0}}})))
}

pub async fn order_count(
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    Json(state.stats_service.get_order_counts().await.unwrap_or(json!({"count": 0, "meta": {"totals": {"succeeded": 0, "failed": 0, "created": 0}}})))
}

pub async fn mrr(
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    Json(state.stats_service.get_mrr().await.unwrap_or(json!({"stats": [], "meta": {"totals": []}})))
}

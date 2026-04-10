//! Content API: Recommendations endpoint.
//! 
//! Read-only endpoint for retrieving site recommendations.
//! Ghost 5.x feature for cross-site recommendations.
//! Currently returns empty list (placeholder implementation).
//! Requires Content API key authentication.
//! 
//! # Endpoints
//! - `GET /recommendations` - List recommendations

use crate::api::common::{build_ghost_response, GhostParams};
use crate::models::AppState;
use axum::{
    extract::{Query, State},
    Json,
};
use serde_json::Value;
use std::sync::Arc;

pub async fn browse_recommendations(
    State(_state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    Json(build_ghost_response("recommendations", Vec::<Value>::new(), 0, &params))
}

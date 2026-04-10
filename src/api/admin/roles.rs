//! Admin API: Roles management.
//! 
//! Read-only endpoint for retrieving user roles and permissions.
//! 
//! # Endpoints
//! - `GET /roles` - List user roles

use axum::{
    routing::get,
    Router,
    response::{Json, IntoResponse},
    extract::{State, Query},
};
use serde::Deserialize;
use serde_json::json;
use crate::models::{AppState, Role};
use std::sync::Arc;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/roles", get(browse_roles))
}

#[derive(Deserialize)]
struct RolesParams {
    permissions: Option<String>,
    #[serde(rename = "limit")]
    _limit: Option<String>,
}

async fn browse_roles(
    State(state): State<Arc<AppState>>,
    Query(params): Query<RolesParams>,
) -> impl IntoResponse {
    // If permissions=assign is passed, only return assignable roles
    let roles = if params.permissions.as_deref() == Some("assign") {
        sqlx::query_as!(
            Role,
            r#"
            SELECT id, name, description, created_at, created_by, updated_at, updated_by
            FROM roles
            WHERE name IN ('Administrator', 'Editor', 'Author', 'Contributor')
            ORDER BY name ASC
            "#
        )
        .fetch_all(&state.db)
        .await
    } else {
        sqlx::query_as!(
            Role,
            r#"
            SELECT id, name, description, created_at, created_by, updated_at, updated_by
            FROM roles
            ORDER BY name ASC
            "#
        )
        .fetch_all(&state.db)
        .await
    };

    match roles {
        Ok(list) => Json(json!({ "roles": list })).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch roles: {:?}", e);
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}


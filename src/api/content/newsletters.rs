//! Content API: Newsletters endpoint.
//! 
//! Read-only endpoint for retrieving email newsletters.
//! Returns newsletter configurations for Ghost email functionality.
//! Requires Content API key authentication.
//! 
//! # Endpoints
//! - `GET /newsletters` - List active newsletters

use crate::api::common::{build_ghost_response, GhostParams};
use crate::models::AppState;
use axum::{
    extract::{Query, State},
    Json,
};
use chrono::NaiveDateTime;
use serde_json::Value;
use std::sync::Arc;

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct NewsletterRaw {
    pub id: String,
    pub uuid: String,
    pub name: String,
    pub description: Option<String>,
    pub slug: String,
    pub sender_email: Option<String>,
    pub subscribe_on_signup: i8,
    pub visibility: String,
    pub sort_order: u32,
    pub created_at: NaiveDateTime,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(serde::Serialize)]
pub struct Newsletter {
    pub id: String,
    pub uuid: String,
    pub name: String,
    pub description: Option<String>,
    pub slug: String,
    pub sender_email: Option<String>,
    pub subscribe_on_signup: bool,
    pub visibility: String,
    pub sort_order: u32,
    pub created_at: NaiveDateTime,
    pub updated_at: Option<NaiveDateTime>,
}

pub async fn browse_newsletters(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let limit = params.get_limit();
    let offset = params.get_offset();

    let newsletters_raw = sqlx::query_as!(
        NewsletterRaw,
        r#"
        SELECT 
            id, uuid, name, description, slug, sender_email, 
            subscribe_on_signup, visibility, sort_order, 
            created_at, updated_at
        FROM newsletters
        ORDER BY sort_order ASC
        LIMIT ? OFFSET ?
        "#,
        limit,
        offset
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let newsletters: Vec<Newsletter> = newsletters_raw
        .into_iter()
        .map(|n| Newsletter {
            id: n.id,
            uuid: n.uuid,
            name: n.name,
            description: n.description,
            slug: n.slug,
            sender_email: n.sender_email,
            subscribe_on_signup: n.subscribe_on_signup != 0,
            visibility: n.visibility,
            sort_order: n.sort_order,
            created_at: n.created_at,
            updated_at: n.updated_at,
        })
        .collect();

    let total = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM newsletters"
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or(0) as u32;

    Json(build_ghost_response("newsletters", newsletters, total, &params))
}

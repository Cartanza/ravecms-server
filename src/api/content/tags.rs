//! Content API: Tags endpoint.
//! 
//! Read-only endpoint for retrieving public tags (visibility='public').
//! Requires Content API key authentication.
//! 
//! # Endpoints
//! - `GET /tags` - List public tags
//! - `GET /tags/{id}` - Get tag by ID
//! - `GET /tags/slug/{slug}` - Get tag by slug

use crate::api::api_models::GhostTag;
use crate::api::common::{build_ghost_response, filter_vec, GhostParams};
use crate::models::{AppState, Tag};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn browse_tags(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let limit = params.get_limit();
    let offset = params.get_offset();

    let raw_tags: Vec<Tag> = sqlx::query_as!(
        Tag,
        r#"
        SELECT id, name, slug, description, feature_image, visibility, meta_title, meta_description, og_image, og_title, og_description, twitter_image, twitter_title, twitter_description, codeinjection_head, codeinjection_foot, canonical_url, accent_color, created_at, updated_at, '' as url, 0 as count
        FROM tags
        WHERE visibility = 'public'
        ORDER BY name ASC
        LIMIT ? OFFSET ?
        "#,
        limit,
        offset
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let tags_res: Vec<GhostTag> = raw_tags
        .into_iter()
        .map(GhostTag::from_model)
        .collect();

    let total = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM tags WHERE visibility = 'public'"
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or(0) as u32;

    Json(build_ghost_response("tags", tags_res, total, &params))
}

pub async fn read_tag_by_id(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let tag = sqlx::query_as!(
        Tag,
        r#"
        SELECT id, name, slug, description, feature_image, visibility, meta_title, meta_description, og_image, og_title, og_description, twitter_image, twitter_title, twitter_description, codeinjection_head, codeinjection_foot, canonical_url, accent_color, created_at, updated_at, '' as url, 0 as count
        FROM tags
        WHERE id = ? AND visibility = 'public'
        LIMIT 1
        "#,
        id
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None)
    .map(GhostTag::from_model);

    match tag {
        Some(t) => Json(json!({ "tags": filter_vec(vec![t], &params.fields) })),
        None => Json(json!({ "tags": [] })),
    }
}

pub async fn read_tag_by_slug(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let tag = sqlx::query_as!(
        Tag,
        r#"
        SELECT id, name, slug, description, feature_image, visibility, meta_title, meta_description, og_image, og_title, og_description, twitter_image, twitter_title, twitter_description, codeinjection_head, codeinjection_foot, canonical_url, accent_color, created_at, updated_at, '' as url, 0 as count
        FROM tags
        WHERE slug = ? AND visibility = 'public'
        LIMIT 1
        "#,
        slug
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None)
    .map(GhostTag::from_model);

    match tag {
        Some(t) => Json(json!({ "tags": filter_vec(vec![t], &params.fields) })),
        None => Json(json!({ "tags": [] })),
    }
}

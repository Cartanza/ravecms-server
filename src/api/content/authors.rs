//! Content API: Authors endpoint.
//! 
//! Read-only endpoint for retrieving active author profiles.
//! Requires Content API key authentication.
//! 
//! # Endpoints
//! - `GET /authors` - List all active authors
//! - `GET /authors/{id}` - Get author by ID
//! - `GET /authors/slug/{slug}` - Get author by slug

use crate::api::api_models::GhostAuthor;
use crate::api::common::{build_ghost_response, filter_vec, GhostParams};
use crate::models::{AppState, Author};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn browse_authors(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let limit = params.get_limit();
    let offset = params.get_offset();

    let raw_authors: Vec<Author> = sqlx::query_as!(
        Author,
        r#"
        SELECT id, name, slug, email, profile_image, cover_image, bio, website, location, facebook, twitter, meta_title, meta_description, status, '' as "url!"
        FROM users
        WHERE status = 'active'
        ORDER BY name ASC
        LIMIT ? OFFSET ?
        "#,
        limit,
        offset
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let authors_res: Vec<GhostAuthor> = raw_authors
        .into_iter()
        .map(GhostAuthor::from_model)
        .collect();

    let total = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM users WHERE status = 'active'"
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or(0) as u32;

    Json(build_ghost_response("authors", authors_res, total, &params))
}

pub async fn read_author_by_id(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let author = sqlx::query_as!(
        Author,
        r#"
        SELECT id, name, slug, email, profile_image, cover_image, bio, website, location, facebook, twitter, meta_title, meta_description, status, '' as "url!"
        FROM users
        WHERE id = ? AND status = 'active'
        LIMIT 1
        "#,
        id
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None)
    .map(GhostAuthor::from_model);

    match author {
        Some(a) => Json(json!({ "authors": filter_vec(vec![a], &params.fields) })),
        None => Json(json!({ "authors": [] })),
    }
}

pub async fn read_author_by_slug(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let author = sqlx::query_as!(
        Author,
        r#"
        SELECT id, name, slug, email, profile_image, cover_image, bio, website, location, facebook, twitter, meta_title, meta_description, status, '' as "url!"
        FROM users
        WHERE slug = ? AND status = 'active'
        LIMIT 1
        "#,
        slug
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None)
    .map(GhostAuthor::from_model);

    match author {
        Some(a) => Json(json!({ "authors": filter_vec(vec![a], &params.fields) })),
        None => Json(json!({ "authors": [] })),
    }
}

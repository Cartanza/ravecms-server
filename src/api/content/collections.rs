//! Content API: Collections endpoint.
//! 
//! Read-only endpoint for retrieving Cartanza content collections.
//! Custom endpoint for e-commerce/collection functionality.
//! Requires Content API key authentication.
//! 
//! # Endpoints
//! - `GET /collections/{id}` - Get collection by ID

use crate::api::common::absolute_url;
use crate::models::{AppState, CartanzaCollection};
use axum::{
    extract::{Path, State},
    Json,
};
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn read_collection_by_id(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Json<Value> {
    let collection = sqlx::query_as!(
        CartanzaCollection,
        "SELECT id, title, description, slug, published_at, created_at, image_alt, image_height, image_src, image_width FROM cartanza_collections WHERE id = ?",
        id
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None)
    .map(|mut c| {
        c.image_src = absolute_url(&c.image_src);
        c
    });

    match collection {
        Some(c) => Json(json!({ "cartanzacollections": vec![c] })),
        None => Json(json!({ "cartanzacollections": [] })),
    }
}

pub async fn read_collection_by_slug(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> Json<Value> {
    let collection = sqlx::query_as!(
        CartanzaCollection,
        "SELECT id, title, description, slug, published_at, created_at, image_alt, image_height, image_src, image_width FROM cartanza_collections WHERE slug = ?",
        slug
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None)
    .map(|mut c| {
        c.image_src = absolute_url(&c.image_src);
        c
    });

    match collection {
        Some(c) => Json(json!({ "cartanzacollections": vec![c] })),
        None => Json(json!({ "cartanzacollections": [] })),
    }
}

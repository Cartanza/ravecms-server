//! Collections route - Collection listing page.
//! 
//! Renders the main collections index showing all collections.

use crate::models::*;
use crate::render_template;
use crate::routes::CurrentMember;
use axum::{
    extract::State,
    response::{Html, IntoResponse},
};
use serde_json::json;
use std::sync::Arc;

pub async fn collections(
    State(state): State<Arc<AppState>>,
    preview: Option<axum::extract::Extension<PreviewData>>,
    member: Option<axum::Extension<CurrentMember>>,
) -> impl IntoResponse {
    let collections: Vec<CartanzaCollection> = sqlx::query_as!(
        CartanzaCollection,
        "SELECT id, title, description, slug, published_at, created_at, image_alt, image_height, image_src, image_width FROM cartanza_collections WHERE published_at IS NOT NULL"
    )
    .fetch_all(&state.db)
    .await
    .unwrap();

    let data = json!({
        "cartanzacollections": collections,
        "relativeUrl": "/collections"
    });
    let rendered = render_template(&state, "cartanza-collections", data, None, member.map(|m| m.0 .0), preview.map(|p| p.0),
    )
    .await;

    Html(rendered)
}

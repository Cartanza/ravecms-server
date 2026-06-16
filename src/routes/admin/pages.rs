//! Admin pages route - Page management.
//! 
//! Handles static page listing and editor pages.

use crate::models::*;
use crate::render_template;
use crate::services::post_service::PostService;
use axum::{
    extract::State,
    http::HeaderMap,
    response::{Html, IntoResponse},
};
use serde_json::json;
use std::sync::Arc;

pub async fn list_pages(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let post_service = PostService::new(state.db.clone());
    let pages = post_service.get_pages(
        50,
        Some(crate::services::post_service::OrderBy {
            name: "created_at".to_string(),
            direction: "desc".to_string(),
        }),
    ).await.unwrap_or_default();

    let data = json!({
        "pages": pages,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/pages/list"
    } else {
        "admin/templates/pages/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

//! Admin tags route - Tag management.
//! 
//! Handles tag listing and editor pages.

use crate::models::*;
use crate::render_template;
use crate::services::tag_service::TagService;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
};
use serde_json::json;
use std::sync::Arc;

pub async fn list_tags(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let service = TagService::new(state.db.clone());
    let tags = service.get_tags(100, None).await.unwrap_or_default();

    let data = json!({
        "tags": tags,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/tags/list"
    } else {
        "admin/templates/tags/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

#[derive(serde::Deserialize, Clone, Debug)]
pub struct TagFormData {
    pub name: String,
    pub slug: Option<String>,
    pub description: Option<String>,
    pub feature_image: Option<String>,
    pub accent_color: Option<String>,
}

pub async fn edit_tag(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let service = TagService::new(state.db.clone());
    let tag = service.get_tag_by_id(&id).await.unwrap_or(None);

    let data = json!({
        "tag": tag,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/tags/edit"
    } else {
        "admin/templates/tags/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn update_tag(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    axum::extract::Form(form): axum::extract::Form<TagFormData>,
) -> impl IntoResponse {
    let service = TagService::new(state.db.clone());

    if id == "new" {
        // Create new tag
        let slug = form.slug.clone().unwrap_or_else(|| {
            form.name.to_lowercase().replace(' ', "-").replace(|c| !char::is_alphanumeric(c) && c != '-', "")
        });
        
        match service.create_tag(
            &form.name,
            Some(&slug),
            form.description.as_deref(),
            form.feature_image.as_deref(),
            Some("public"),
            form.accent_color.as_deref(),
        ).await {
            Ok(tag) => {
                let new_id = tag.id.clone();
                let mut h = HeaderMap::new();
                h.insert("hx-request", "true".parse().unwrap());
                let mut response = edit_tag(State(state), axum::extract::Path(new_id.clone()), h).await.into_response();
                response.headers_mut().insert("HX-Push-Url", format!("/ghost/tag/{}/edit", new_id).parse().unwrap());
                response.headers_mut().insert("HX-Trigger", "tagUpdated".parse().unwrap());
                response
            }
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to create tag: {}", e),
            )
                .into_response(),
        }
    } else {
        // Update existing tag
        match service.update_tag(
            &id,
            &form.name,
            form.slug.as_deref(),
            form.description.as_deref(),
            form.feature_image.as_deref(),
            None,
            form.accent_color.as_deref(),
        ).await {
            Ok(_tag) => {
                let mut h = HeaderMap::new();
                h.insert("hx-request", "true".parse().unwrap());
                let mut response = edit_tag(State(state), axum::extract::Path(id.clone()), h).await.into_response();
                response.headers_mut().insert("HX-Trigger", "tagUpdated".parse().unwrap());
                response
            }
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to update tag: {}", e),
            )
                .into_response(),
        }
    }
}

use axum::{
    routing::{get, post, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path, Query},
    http::StatusCode,
    Extension,
};
use serde::Deserialize;
use serde_json::json;
use crate::models::{AppState, ActionEvent};
use crate::services::tag_service::TagService;
use crate::services::action_helpers;
use crate::api::admin::middleware::AdminAuthContext;
use std::sync::Arc;
use crate::api::common::GhostParams;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/tags", get(browse_tags))
        .route("/tags/", get(browse_tags))
        .route("/tags", post(add_tag))
        .route("/tags/", post(add_tag))
        .route("/tags/{id}", get(read_tag))
        .route("/tags/{id}/", get(read_tag))
        .route("/tags/{id}", put(edit_tag))
        .route("/tags/{id}/", put(edit_tag))
        .route("/tags/{id}", delete(destroy_tag))
        .route("/tags/slug/{slug}", get(read_tag_by_slug))
}

async fn browse_tags(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> impl IntoResponse {
    let limit = params.get_limit() as u32;
    let offset = params.get_offset() as u32;

    let service = TagService::new(state.db.clone());
    let tags = service.get_all_tags(limit, offset)
        .await
        .unwrap_or_default();

    Json(json!({ "tags": tags })).into_response()
}

async fn read_tag(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let service = TagService::new(state.db.clone());
    
    match service.get_tag_by_id(&id).await {
        Ok(Some(tag)) => Json(json!({ "tags": vec![tag] })).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Tag not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch tag: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn read_tag_by_slug(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> impl IntoResponse {
    let service = TagService::new(state.db.clone());
    
    match service.get_tag(&slug).await {
        Ok(Some(tag)) => Json(json!({ "tags": vec![tag] })).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Tag not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch tag: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

#[derive(Deserialize)]
struct TagCreatePayload {
    tags: Vec<TagInput>,
}

#[derive(Deserialize)]
struct TagInput {
    name: String,
    slug: Option<String>,
    description: Option<String>,
    feature_image: Option<String>,
    visibility: Option<String>,
    accent_color: Option<String>,
}

async fn add_tag(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
    Json(payload): Json<TagCreatePayload>,
) -> impl IntoResponse {
    if payload.tags.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No tag data provided"}] }))).into_response();
    }

    let input = &payload.tags[0];
    let service = TagService::new(state.db.clone());
    
    let slug = input.slug.clone().unwrap_or_else(|| {
        input.name.to_lowercase().replace(' ', "-")
    });

    match service.create_tag(
        &input.name,
        Some(&slug),
        input.description.as_deref(),
        input.feature_image.as_deref(),
        input.visibility.as_deref(),
        input.accent_color.as_deref(),
    ).await {
        Ok(tag) => {
            let (actor_id, actor_type) = auth.actor();
            let _ = action_helpers::record_tag_action(
                &state.db,
                &tag.id,
                &actor_id,
                actor_type,
                ActionEvent::Added,
                Some(&tag.name),
            ).await;

            (StatusCode::CREATED, Json(json!({ "tags": vec![tag] }))).into_response()
        },
        Err(e) => {
            tracing::error!("Failed to create tag: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn edit_tag(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Extension(auth): Extension<AdminAuthContext>,
    Json(payload): Json<TagCreatePayload>,
) -> impl IntoResponse {
    if payload.tags.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No tag data provided"}] }))).into_response();
    }

    let input = &payload.tags[0];
    let service = TagService::new(state.db.clone());

    match service.update_tag(
        &id,
        &input.name,
        input.slug.as_deref(),
        input.description.as_deref(),
        input.feature_image.as_deref(),
        input.visibility.as_deref(),
        input.accent_color.as_deref(),
    ).await {
        Ok(tag) => {
            let (actor_id, actor_type) = auth.actor();
            let _ = action_helpers::record_tag_action(
                &state.db,
                &tag.id,
                &actor_id,
                actor_type,
                ActionEvent::Edited,
                Some(&tag.name),
            ).await;

            Json(json!({ "tags": vec![tag] })).into_response()
        },
        Err(e) => {
            tracing::error!("Failed to update tag: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn destroy_tag(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Extension(auth): Extension<AdminAuthContext>,
) -> impl IntoResponse {
    let service = TagService::new(state.db.clone());
    
    match service.delete_tag(&id).await {
        Ok(_) => {
            let (actor_id, actor_type) = auth.actor();
            let _ = action_helpers::record_tag_action(
                &state.db,
                &id,
                &actor_id,
                actor_type,
                ActionEvent::Deleted,
                None, // Cannot get name after delete unless we fetch it before
            ).await;

            StatusCode::NO_CONTENT.into_response()
        },
        Err(e) => {
            tracing::error!("Failed to delete tag: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

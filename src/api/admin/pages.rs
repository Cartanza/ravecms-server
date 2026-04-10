use axum::{
    routing::{get, post, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path, Query},
    http::StatusCode,
    Extension,
};
use serde::{Deserialize};
use serde_json::{json};
use crate::models::{AppState, PostInput, ActionEvent};
use crate::services::post_service::PostService;
use crate::services::action_helpers;
use crate::api::admin::middleware::AdminAuthContext;
use std::sync::Arc;
use crate::api::common::GhostParams;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/pages", get(browse_pages))
        .route("/pages/", get(browse_pages))
        .route("/pages", post(add_page))
        .route("/pages/{id}", get(read_page))
        .route("/pages/{id}", put(edit_page))
        .route("/pages/{id}", delete(destroy_page))
        .route("/pages/slug/{slug}", get(read_page_by_slug))
}

async fn browse_pages(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> impl IntoResponse {
    let limit = params.get_limit();
    let offset = params.get_offset();

    let post_service = PostService::new(state.db.clone());
    let pages = post_service.get_pages_paginated(limit, offset).await;

    match pages {
        Ok(p) => Json(json!({ "pages": p })).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch pages: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn read_page(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let post_service = PostService::new(state.db.clone());
    let page = post_service.get_page_by_id(&id).await;

    match page {
        Ok(Some(p)) => Json(json!({ "pages": vec![p] })).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Page not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch page: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn read_page_by_slug(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> impl IntoResponse {
    let post_service = PostService::new(state.db.clone());
    let page = post_service.get_page(&slug).await;

    match page {
        Ok(Some(p)) => Json(json!({ "pages": vec![p] })).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Page not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch page: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

#[derive(Deserialize)]
struct PageCreatePayload {
    pages: Vec<PostInput>,
}

async fn add_page(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
    Json(payload): Json<PageCreatePayload>,
) -> impl IntoResponse {
    if payload.pages.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No page data provided"}] }))).into_response();
    }

    let input = &payload.pages[0];
    let post_service = PostService::new(state.db.clone());

    match post_service.create_page(input.clone()).await {
        Ok(page) => {
            // Record action
            let (actor_id, actor_type) = auth.actor();
            let _ = action_helpers::record_post_action(
                &state.db,
                &page.id,
                &actor_id,
                actor_type,
                ActionEvent::Added,
                page.title.as_deref(),
            ).await;

            (StatusCode::CREATED, Json(json!({ "pages": vec![page] }))).into_response()
        },
        Err(e) => {
            tracing::error!("Failed to create page: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn edit_page(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Extension(auth): Extension<AdminAuthContext>,
    Json(payload): Json<PageCreatePayload>,
) -> impl IntoResponse {
    if payload.pages.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No page data provided"}] }))).into_response();
    }

    let input = &payload.pages[0];
    let post_service = PostService::new(state.db.clone());

    match post_service.update_page(&id, input.clone()).await {
        Ok(page) => {
            // Record action
            let (actor_id, actor_type) = auth.actor();
            let _ = action_helpers::record_post_action(
                &state.db,
                &page.id,
                &actor_id,
                actor_type,
                ActionEvent::Edited,
                page.title.as_deref(),
            ).await;

            Json(json!({ "pages": vec![page] })).into_response()
        },
        Err(e) => {
            tracing::error!("Failed to update page: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn destroy_page(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let post_service = PostService::new(state.db.clone());
    match post_service.delete_page(&id).await {
        Ok(_) => {
            // Record action
            let (actor_id, actor_type) = auth.actor();
            let _ = action_helpers::record_post_action(
                &state.db,
                &id,
                &actor_id,
                actor_type,
                ActionEvent::Deleted,
                None,
            ).await;

            StatusCode::NO_CONTENT.into_response()
        },
        Err(e) => {
            tracing::error!("Failed to delete page: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

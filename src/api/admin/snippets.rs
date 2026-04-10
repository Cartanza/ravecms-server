use axum::{
    routing::{get, post, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path, Query},
    http::StatusCode,
};
use serde::{Deserialize};
use serde_json::{json};
use crate::models::{AppState, Snippet};
use std::sync::Arc;
use crate::api::common::GhostParams;
use uuid::Uuid;
use chrono::Utc;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/snippets", get(browse_snippets))
        .route("/snippets/", get(browse_snippets))
        .route("/snippets", post(add_snippet))
        .route("/snippets/", post(add_snippet))
        .route("/snippets/{id}", get(read_snippet))
        .route("/snippets/{id}/", get(read_snippet))
        .route("/snippets/{id}", put(edit_snippet))
        .route("/snippets/{id}/", put(edit_snippet))
        .route("/snippets/{id}", delete(destroy_snippet))
}

async fn browse_snippets(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> impl IntoResponse {
    let limit = params.get_limit();
    let offset = params.get_offset();

    let snippets = sqlx::query_as!(
        Snippet,
        r#"
        SELECT id, name, mobiledoc, lexical, created_at, updated_at
        FROM snippets
        ORDER BY name ASC
        LIMIT ? OFFSET ?
        "#,
        limit,
        offset
    )
    .fetch_all(&state.db)
    .await;

    match snippets {
        Ok(s) => Json(json!({ "snippets": s })).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch snippets: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn read_snippet(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let snippet = sqlx::query_as!(
        Snippet,
        r#"
        SELECT id, name, mobiledoc, lexical, created_at, updated_at
        FROM snippets
        WHERE id = ?
        LIMIT 1
        "#,
        id
    )
    .fetch_optional(&state.db)
    .await;

    match snippet {
        Ok(Some(s)) => Json(json!({ "snippets": vec![s] })).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Snippet not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch snippet: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

#[derive(Deserialize)]
struct SnippetCreatePayload {
    snippets: Vec<SnippetInput>,
}

#[derive(Deserialize)]
struct SnippetInput {
    name: String,
    mobiledoc: Option<String>,
    lexical: Option<String>,
}

async fn add_snippet(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SnippetCreatePayload>,
) -> impl IntoResponse {
    if payload.snippets.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No snippet data provided"}] }))).into_response();
    }

    let input = &payload.snippets[0];
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().naive_utc();

    let result = sqlx::query!(
        r#"
        INSERT INTO snippets (id, name, mobiledoc, lexical, created_at, updated_at)
        VALUES (?, ?, ?, ?, ?, ?)
        "#,
        id,
        input.name,
        input.mobiledoc,
        input.lexical,
        now,
        now
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            let s = sqlx::query_as!(
                Snippet,
                r#"
                SELECT id, name, mobiledoc, lexical, created_at, updated_at
                FROM snippets
                WHERE id = ?
                "#,
                id
            )
            .fetch_one(&state.db)
            .await;

            match s {
                Ok(snippet) => (StatusCode::CREATED, Json(json!({ "snippets": vec![snippet] }))).into_response(),
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response(),
            }
        }
        Err(e) => {
            tracing::error!("Failed to create snippet: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn edit_snippet(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<SnippetCreatePayload>,
) -> impl IntoResponse {
    if payload.snippets.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No snippet data provided"}] }))).into_response();
    }

    let input = &payload.snippets[0];
    let now = Utc::now().naive_utc();

    let result = sqlx::query!(
        r#"
        UPDATE snippets
        SET name = ?,
            mobiledoc = COALESCE(?, mobiledoc),
            lexical = COALESCE(?, lexical),
            updated_at = ?
        WHERE id = ?
        "#,
        input.name,
        input.mobiledoc,
        input.lexical,
        now,
        id
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            let s = sqlx::query_as!(
                Snippet,
                r#"
                SELECT id, name, mobiledoc, lexical, created_at, updated_at
                FROM snippets
                WHERE id = ?
                "#,
                id
            )
            .fetch_one(&state.db)
            .await;

            match s {
                Ok(snippet) => Json(json!({ "snippets": vec![snippet] })).into_response(),
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response(),
            }
        }
        Err(e) => {
            tracing::error!("Failed to update snippet: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn destroy_snippet(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let result = sqlx::query!("DELETE FROM snippets WHERE id = ?", id)
        .execute(&state.db)
        .await;

    match result {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => {
            tracing::error!("Failed to delete snippet: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

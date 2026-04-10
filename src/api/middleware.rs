//! Content API authentication middleware.
//! 
//! Validates Content API key from query parameter for public content endpoints.
//! The key must be a valid API key with type='content' from the database.

use axum::{
    extract::{Query, Request, State},
    http::StatusCode,
    middleware::Next,
    response::Response,
};
use crate::models::{ApiKey, AppState};
use serde::Deserialize;
use tracing;

#[derive(Deserialize)]
pub struct AuthQuery {
    key: Option<String>,
}

/// Content API key authentication middleware.
/// 
/// Validates the `key` query parameter against database API keys.
/// Returns 401 if key is missing, invalid, or not a content-type key.

pub async fn auth_content_api_key(
    State(state): State<std::sync::Arc<AppState>>,
    Query(query): Query<AuthQuery>,
    mut req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    // 1. Check for key query param
    let key = match query.key {
        Some(k) => k,
        None => return Err(StatusCode::UNAUTHORIZED),
    };

    // 2. Fetch API Key from DB
    // We use query_as! macro if possible, but with inferred types issues we might fallback to raw query_as.
    // However, since we defined the struct, sqlx should be able to check it against DB *if* it can connect.
    // If we assume offline mode or issues, we can use `query_as` which is runtime checked.
    let api_key_result = sqlx::query_as::<_, ApiKey>("SELECT * FROM api_keys WHERE secret = ?")
        .bind(&key)
        .fetch_optional(&state.db)
        .await;

    match api_key_result {
        Ok(Some(api_key)) => {
            // 3. Check type is 'content'
            if api_key.r#type != "content" {
                return Err(StatusCode::UNAUTHORIZED);
            }
            // Insert into request extensions for downstream use if needed
            req.extensions_mut().insert(api_key);
            Ok(next.run(req).await)
        }
        Ok(None) => Err(StatusCode::UNAUTHORIZED),
        Err(e) => {
            tracing::error!("Database error during content API auth: {:?}", e);
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

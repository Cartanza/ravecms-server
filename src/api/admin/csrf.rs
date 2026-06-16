use axum::{
    http::{StatusCode, HeaderMap},
    response::{Response, IntoResponse},
    middleware::Next,
    extract::{Request, State},
};
use tower_sessions::Session;
use crate::models::AppState;
use std::sync::Arc;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct CsrfToken(pub String);

pub async fn csrf_middleware(
    State(state): State<Arc<AppState>>,
    session: Session,
    headers: HeaderMap,
    req: Request,
    next: Next,
) -> Response {
    let method = req.method();
    
    // 1. Get or generate CSRF token from session
    let csrf_session: Option<String> = session.get("csrf_token").await.unwrap_or(None);
    let csrf_stored = match csrf_session {
        Some(token) => token,
        None => {
            let new_token = data_encoding::HEXLOWER.encode(&rand::random::<[u8; 32]>());
            let _ = session.insert("csrf_token", &new_token).await;
            new_token
        }
    };

    // 2. Only enforce for state-changing methods
    if method == "POST" || method == "PUT" || method == "DELETE" || method == "PATCH" {
        // Skip for some routes if needed (e.g. initial login if you want, but better to have it)
        let path = req.uri().path();
        if path == "/ghost/api/admin/signin" {
             return next.run(req).await;
        }

        let mut token_found = false;

        // Check Header
        if let Some(header_token) = headers.get("x-csrf-token") {
            if let Ok(val) = header_token.to_str() {
                if val == csrf_stored {
                    token_found = true;
                }
            }
        }

        // Note: Checking body for Multipart or JSON is harder in generic middleware 
        // without consuming the body. We'll prefer the header for AJAX/API.
        // For standard HTML forms, we might need a specialized extractor or just use the header.
        // If it's HTMX, it usually sends headers.

        if !token_found {
            tracing::warn!("CSRF validation failed for {} {}", method, path);
            return StatusCode::FORBIDDEN.into_response();
        }
    }

    next.run(req).await
}

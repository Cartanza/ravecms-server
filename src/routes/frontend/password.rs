//! Password route - Password-protected content.
//! 
//! Handles password-protected post access.

use crate::models::AppState;
use crate::render_template;
use axum::{
    extract::{Form, State},
    response::{Html, IntoResponse, Redirect, Response},
};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use tower_sessions::Session;

pub async fn get_password(State(state): State<Arc<AppState>>) -> Response {
    let data = json!({
        "form": {},
        "errors": []
    });

    let rendered = render_template(&state, "cartanza-password", data, None, None, None).await;
    Html(rendered).into_response()
}

pub async fn post_password(
    State(state): State<Arc<AppState>>,
    session: Session,
    Form(payload): Form<HashMap<String, String>>,
) -> Response {
    let password = payload.get("password").cloned().unwrap_or_default();

    // 1. Validate password (required, min 1 char)
    if password.is_empty() {
        let data = json!({
            "form": {},
            "errors": [{ "message": "Password is required" }]
        });
        let rendered = render_template(&state, "cartanza-password", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    // 2. Validate password length (max 255 chars for typical usage)
    if password.len() > 255 {
        let data = json!({
            "form": {},
            "errors": [{ "message": "Password too long" }]
        });
        let rendered = render_template(&state, "cartanza-password", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    // Fetch settings
    let site_protected = state
        .settings
        .get_bool("commerce_password_protected")
        .await
        .unwrap_or(false);
    let site_password = state
        .settings
        .get_string("commerce_password")
        .await
        .unwrap_or(None)
        .unwrap_or_default();

    if !site_protected {
        // If not protected, just redirect
        return Redirect::to("/collections").into_response();
    }

    if password == site_password {
        // Valid
        session.insert("password_validated", true).await.unwrap();
        Redirect::to("/collections").into_response()
    } else {
        // Invalid
        let data = json!({
            "form": { "password": password }, // Pre-fill? optional
            "errors": [
                { "message": "Incorrect password" }
            ]
        });

        let rendered = render_template(&state, "cartanza-password", data, None, None, None).await;
        Html(rendered).into_response()
    }
}

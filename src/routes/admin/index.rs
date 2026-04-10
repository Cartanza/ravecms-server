//! Admin index route - Dashboard home.
//! 
//! Renders the main admin dashboard page.

use crate::models::*;
use crate::render_template;
use axum::{
    extract::{State, Extension},
    http::HeaderMap,
    response::{Html, IntoResponse},
};
use crate::api::admin::middleware::AdminAuthContext;
use serde_json::json;
use std::sync::Arc;

pub async fn index(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
) -> impl IntoResponse {
    let user = match auth {
        AdminAuthContext::User { user, .. } => Some(user),
        _ => None,
    };
    let data = json!({
        "admin": "hello", // Assuming template needs member info
    });
    let rendered = render_template(&state, "admin/templates/index", data, user, None, None).await;
    Html(rendered)
}

pub async fn view_site(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let user = match auth {
        AdminAuthContext::User { user, .. } => Some(user),
        _ => None,
    };
    let data = json!({});
    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/site"
    } else {
        "admin/templates/site_index"
    };

    let rendered = render_template(&state, template, data, user, None, None).await;
    Html(rendered)
}

pub async fn view_account(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let user = match auth {
        AdminAuthContext::User { user, .. } => Some(user),
        _ => None,
    };
    let data = json!({});
    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/account"
    } else {
        "admin/templates/account_index"
    };

    let rendered = render_template(&state, template, data, user, None, None).await;
    Html(rendered)
}

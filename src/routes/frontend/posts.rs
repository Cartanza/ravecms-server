//! Posts route - Blog post listing page.
//! 
//! Renders the main blog index showing all published posts.

use crate::models::*;
use crate::routes::CurrentMember;
use crate::services::post_service::{PostService, OrderBy};
use axum::{
    extract::State,
    http::StatusCode,
    response::{Html, IntoResponse},
};
use serde_json::json;
use std::sync::Arc;

pub async fn posts(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
    preview: Option<axum::extract::Extension<PreviewData>>,
    member: Option<axum::Extension<CurrentMember>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let locale = headers.get("accept-language").and_then(|h| h.to_str().ok()).map(|s| s.to_string());

    // Validate page (optional, default 1)
    let page: u32 = match params.get("page") {
        Some(p) => match p.parse() {
            Ok(p) => p,
            Err(_) => {
                return (StatusCode::BAD_REQUEST, "Invalid page").into_response();
            }
        },
        None => 1,
    };
    if page < 1 {
        return (StatusCode::BAD_REQUEST, "page must be >= 1").into_response();
    }

    // Validate limit (optional, default 15, max 100)
    let limit: u32 = match params.get("limit") {
        Some(l) => match l.parse() {
            Ok(l) => l,
            Err(_) => {
                return (StatusCode::BAD_REQUEST, "Invalid limit").into_response();
            }
        },
        None => 15,
    };
    if limit < 1 || limit > 100 {
        return (StatusCode::BAD_REQUEST, "limit must be 1-100").into_response();
    }

    let post_service = PostService::new(state.db.clone());
    let offset = (page - 1) * limit;
    let order = Some(OrderBy {
        name: "published_at".to_string(),
        direction: "desc".to_string(),
    });
    let (posts_res, total_res) = tokio::join!(
        post_service.get_posts(limit, offset, order, Some("status:published")),
        post_service.get_posts_total("post", Some("status:published"))
    );
    let mut posts = posts_res.unwrap_or_default();
    let total_posts = total_res.unwrap_or(posts.len() as u32);

    // 2. Check access for all posts
    let member_ref = member.as_ref().map(|m| &m.0.0);
    state.content_access_service.check_access_batch(&mut posts, member_ref).await;

    let pagination = json!({
        "page": page,
        "limit": limit,
        "pages": (total_posts as f32 / limit as f32).ceil() as u32,
        "total": total_posts,
        "prev": if page > 1 { Some(page - 1) } else { None },
        "next": if total_posts > page * limit { Some(page + 1) } else { None }
    });

    let rendered = crate::render_template_with_locale(
        &state,
        "index",
        json!({
            "posts": posts,
            "pagination": pagination,
            "relativeUrl": "/",
            "context": ["home", "index"],
            "is_portal_preview": params.get("v").map(|v| v == "modal-portal-settings").unwrap_or(false)
        }),
        None,
        member.map(|m| m.0 .0),
        preview.map(|p| p.0),
        locale,
    )
    .await;

    Html(rendered).into_response()
}

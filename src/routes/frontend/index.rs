//! Home route - The blog's front page.
//! 
//! Displays the latest posts and handles homepage settings.

use crate::models::*;
use crate::routes::CurrentMember;
use crate::services::post_service::{PostService, OrderBy};
use axum::{
    extract::State,
    response::{Html, IntoResponse},
};
use serde_json::json;
use std::sync::Arc;

pub async fn index(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
    preview: Option<axum::extract::Extension<PreviewData>>,
    member: Option<axum::Extension<CurrentMember>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let locale = headers.get("accept-language").and_then(|h| h.to_str().ok()).map(|s| s.to_string());

    // Check homepage settings
    let homepage_type = state.settings.get_string("homepage_type").await.unwrap_or(None).unwrap_or_else(|| "posts".to_string());
    
    if homepage_type == "page" {
        if let Some(page_slug) = state.settings.get_string("homepage_page_slug").await.unwrap_or(None) {
            let post_service = PostService::new(state.db.clone());
            if let Ok(Some(page)) = post_service.get_post(&page_slug).await {
                if page.r#type == "page" {
                    let template_name = {
                        let hbs = state.hbs.read().await;
                        let t = format!("page-{}", page_slug);
                        if hbs.get_template(&t).is_some() {
                            t
                        } else {
                            "page".to_string()
                        }
                    };

                    let rendered = crate::render_template_with_locale(
                        &state,
                        &template_name,
                        json!({
                            "post": page,
                            "page": page,
                            "relativeUrl": "/",
                            "context": ["page"],
                            "is_portal_preview": params.get("v").map(|v| v == "modal-portal-settings").unwrap_or(false)
                        }),
                        None,
                        member.map(|m| m.0 .0),
                        preview.map(|p| p.0),
                        locale,
                    )
                    .await;
                    return Html(rendered).into_response();
                }
            }
        }
    }

    let post_service = PostService::new(state.db.clone());
    let order = Some(OrderBy {
        name: "published_at".to_string(),
        direction: "desc".to_string(),
    });
    let (posts_res, total_res) = tokio::join!(
        post_service.get_posts(15, 0, order, Some("status:published")),
        post_service.get_posts_total("post", Some("status:published"))
    );
    let mut posts = posts_res.unwrap_or_default();
    let total_posts = total_res.unwrap_or(posts.len() as u32);

    // 2. Check access for all posts
    let member_ref = member.as_ref().map(|m| &m.0.0);
    state.content_access_service.check_access_batch(&mut posts, member_ref).await;

    let pagination = json!({
        "page": 1,
        "limit": 15,
        "pages": (total_posts as f32 / 15.0).ceil() as u32,
        "total": total_posts,
        "prev": null,
        "next": if total_posts > 15 { Some(2) } else { None }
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

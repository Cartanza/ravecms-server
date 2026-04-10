//! Post route - Single blog post page.
//! 
//! Renders individual blog post pages by slug.
//! Handles preview mode, member access, and post rendering.

use crate::models::*;
use crate::routes::CurrentMember;
use crate::services::post_service::PostService;
use axum::{
    extract::{Path, State},
    response::{Html, IntoResponse},
};
use std::sync::Arc;

pub async fn post(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
    Path(slug): Path<String>,
    preview: Option<axum::extract::Extension<PreviewData>>,
    member: Option<axum::Extension<CurrentMember>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let locale = headers.get("accept-language").and_then(|h| h.to_str().ok()).map(|s| s.to_string());

    // 1. Validate slug (required, valid format, max length)
    if slug.is_empty() {
        return crate::routes::render_error_with_locale(
            &state,
            axum::http::StatusCode::BAD_REQUEST,
            "Slug is required",
            member.map(|m| m.0 .0),
            locale.clone(),
        )
        .await;
    }
    if slug.len() > 100 {
        return crate::routes::render_error_with_locale(
            &state,
            axum::http::StatusCode::BAD_REQUEST,
            "Slug too long",
            member.map(|m| m.0 .0),
            locale.clone(),
        )
        .await;
    }
    if !crate::validation::validate_slug(&slug) {
        return crate::routes::render_error_with_locale(
            &state,
            axum::http::StatusCode::NOT_FOUND,
            "Post not found",
            member.map(|m| m.0 .0),
            locale.clone(),
        )
        .await;
    }

    let post_service = PostService::new(state.db.clone());
    let raw_post = post_service.get_post(&slug).await.unwrap();

    match raw_post {
        Some(mut post) => {

            // 4. Check content access
            let member_ref = member.as_ref().map(|m| &m.0.0);
            post.access = state.content_access_service.check_access(&post.id, &post.visibility, member_ref).await;

            // If no access, we should ideally restrict the content
            if !post.access {
                // Ghost typically shows a preview/excerpt instead of full content
                let excerpt = post.custom_excerpt.clone().unwrap_or_else(|| {
                    // Fallback: take a snippet of HTML if no excerpt
                    post.html.as_ref().map(|h| {
                        let snippet: String = h.chars().take(200).collect();
                        format!("{}...", snippet)
                    }).unwrap_or_default()
                });

                // Create a beautiful Ghost-like paywall CTA
                let cta = format!(
                    "<p class=\"gh-post-excerpt\" style=\"text-align: center;\">{}</p>\
                    <div class=\"gh-post-upgrade-cta\" style=\"text-align: center; border: 1px solid gray; padding: 20px;\">\
                        <h2>This post is for members only</h2>\
                        <p>Subscribe now to read the full story.</p>\
                        <a href=\"#/portal/signup\" data-portal=\"signup\">Subscribe now</a>\
                    </div>",
                    excerpt
                );
                post.html = Some(cta);
            }

            // 5. Run post_transform plugin pipeline
            if let Some(html) = post.html.take() {
                match state.plugin_manager.invoke_post_transform_pipeline(html, &state.db).await {
                    Ok(transformed) => post.html = Some(transformed),
                    Err(e) => {
                        tracing::error!("Post transform pipeline error: {:?}", e);
                    }
                }
            }

            let current_post_id = post.id.clone();
            let current_published_at = post.published_at;

            let prev_post = if let Some(published_at) = current_published_at {
                post_service
                    .get_prev_post(&current_post_id, published_at)
                    .await
                    .unwrap_or(None)
            } else {
                None
            };

            let next_post = if let Some(published_at) = current_published_at {
                post_service
                    .get_next_post(&current_post_id, published_at)
                    .await
                    .unwrap_or(None)
            } else {
                None
            };

            // 1. Determine the base context and default template
            let context_str = if post.r#type == "post" { "post" } else { "page" };

            // 2. Resolve the template name (checking custom_template)
            let template = post.custom_template.as_deref().unwrap_or(context_str).to_string();

            // 3. Build the data with references (avoids Cloning large post.html)
            #[derive(serde::Serialize)]
            struct PostRenderData<'a> {
                post: &'a PostEntry,
                page: Option<&'a PostEntry>, // Ghost templates use @page or @post interchangeably
                prev_post: Option<PostEntry>,
                next_post: Option<PostEntry>,
                #[serde(rename = "relativeUrl")]
                relative_url: String,
                context: Vec<&'a str>,
                is_portal_preview: bool,
            }

            let data = PostRenderData {
                post: &post,
                page: if context_str == "page" { Some(&post) } else { None }, // Borrow, don't Clone!
                prev_post,
                next_post,
                relative_url: format!("/{}", slug),
                context: vec![context_str],
                is_portal_preview: params.get("v").map(|v| v == "modal-portal-settings").unwrap_or(false),
            };

            // 4. Render
            let rendered = crate::render_template_with_locale(
                &state, 
                &template, 
                data, 
                None, 
                member.map(|m| m.0 .0), 
                preview.map(|p| p.0), 
                locale.clone()
            ).await;
        
            Html(rendered).into_response()
        }
        None => {
            // Check if this is an offer code
            let offer_id = sqlx::query_scalar!(
                "SELECT id FROM offers WHERE code = ? AND active = 1 LIMIT 1",
                slug
            )
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();

            if let Some(id) = offer_id {
                return axum::response::Redirect::to(&format!("/#/portal/offers/{}", id)).into_response();
            }

            crate::routes::render_error_with_locale(
                &state,
                axum::http::StatusCode::NOT_FOUND,
                "Post not found",
                member.map(|m| m.0 .0),
                locale,
            )
            .await
        }
    }
}

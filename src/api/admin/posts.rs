use axum::{
    routing::{get, post, put, delete},
    Router,
    response::{Json, IntoResponse, Html},
    extract::{State, Path, Query},
    http::StatusCode,
    Extension,
};
use serde::{Deserialize};
use serde_json::{json};
use crate::models::{AppState, Post, PostInput, ActionEvent};
use crate::services::post_service::PostService;
use crate::services::action_helpers;
use crate::api::admin::middleware::AdminAuthContext;
use std::sync::Arc;
use crate::api::common::GhostParams;



pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/posts", get(browse_posts))
        .route("/posts/", get(browse_posts))
        .route("/posts", post(add_post))
        .route("/posts/", post(add_post))
        .route("/posts/{id}", get(read_post))
        .route("/posts/{id}/edit", put(edit_post))
        .route("/posts/{id}", delete(destroy_post))
        .route("/posts/slug/{slug}", get(read_post_by_slug))
        .route("/posts/{id}/email-preview", get(email_preview))
        .route("/posts/form-data", get(get_form_data))
        .route("/posts/form-data/", get(get_form_data))
}

pub(crate) fn format_post_response(post: Post) -> serde_json::Value {
    let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    let mut val = serde_json::to_value(&post).unwrap();
    if let Some(obj) = val.as_object_mut() {
        let slug = post.slug.as_deref().unwrap_or("");
        obj.insert("url".to_string(), serde_json::json!(format!("{}/{}", ghost_url_base, slug)));
        
        if let Some(featured) = obj.get("featured") {
            if let Some(num) = featured.as_i64() {
                obj.insert("featured".to_string(), serde_json::Value::Bool(num != 0));
            }
        }
        if let Some(show) = obj.get("show_title_and_feature_image") {
            if let Some(num) = show.as_i64() {
                obj.insert("show_title_and_feature_image".to_string(), serde_json::Value::Bool(num != 0));
            }
        }

        for date_field in ["created_at", "updated_at", "published_at"] {
            if let Some(date_val) = obj.get(date_field) {
                if let Some(s) = date_val.as_str() {
                    let formatted = format!("{}.000Z", s);
                    obj.insert(date_field.to_string(), serde_json::Value::String(formatted));
                }
            }
        }

        if !obj.contains_key("mobiledoc") {
            obj.insert("mobiledoc".to_string(), serde_json::Value::Null);
        }

        for (_, v) in obj.iter_mut() {
            if let Some(s) = v.as_str() {
                if s.contains("__GHOST_URL__") {
                    *v = serde_json::Value::String(s.replace("__GHOST_URL__", ghost_url_base));
                }
            }
        }
    }
    val
}


async fn browse_posts(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> impl IntoResponse {
    let limit = params.get_limit();
    let offset = params.get_offset();

    let post_service = PostService::new(state.db.clone());
    let posts_result = post_service.get_posts_admin(limit, offset, params.filter.as_deref()).await;

    match posts_result {
        Ok((posts, total_count)) => {
            let posts_with_urls: Vec<serde_json::Value> = posts.into_iter().map(format_post_response).collect();

            let response = crate::api::common::build_ghost_response("posts", posts_with_urls, total_count, &params);
            Json(response).into_response()
        },
        Err(e) => {
            tracing::error!("Failed to fetch posts: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn read_post(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let post_service = PostService::new(state.db.clone());
    let post = post_service.get_post_admin_by_id(&id).await;

    match post {
        Ok(Some(p)) => {
            // Fetch tags and authors to include in response
            let tags = post_service.get_post_tags(&id).await.unwrap_or_default();
            let authors = post_service.get_post_authors(&id).await.unwrap_or_default();
            
            let mut response_post = format_post_response(p);
            if let serde_json::Value::Object(ref mut obj) = response_post {
                obj.insert("tags".to_string(), json!(tags));
                obj.insert("authors".to_string(), json!(authors));
            }
            
            Json(json!({ "posts": vec![response_post] })).into_response()
        }
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Post not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch post: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn read_post_by_slug(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> impl IntoResponse {
    let post_service = PostService::new(state.db.clone());
    let post = post_service.get_post_admin_by_slug(&slug).await;

    match post {
        Ok(Some(p)) => Json(json!({ "posts": vec![format_post_response(p)] })).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Post not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch post: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

#[derive(Deserialize)]
struct PostCreatePayload {
    posts: Vec<PostInput>,
}

async fn add_post(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
    Json(payload): Json<PostCreatePayload>,
) -> impl IntoResponse {
    tracing::info!("Received add_post request with {} posts", payload.posts.len());
    if payload.posts.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No post data provided"}] }))).into_response();
    }

    let input = &payload.posts[0];
    let post_service = PostService::new(state.db.clone());

    match post_service.create_post(input.clone()).await {
        Ok(post) => {
            // Record action
            let (actor_id, actor_type) = auth.actor();
            let _ = action_helpers::record_post_action(
                &state.db,
                &post.id,
                &actor_id,
                actor_type,
                ActionEvent::Added,
                post.title.as_deref(),
            ).await;

            // Fetch tags and authors to include in response
            let tags = post_service.get_post_tags(&post.id).await.unwrap_or_default();
            let authors = post_service.get_post_authors(&post.id).await.unwrap_or_default();
            
            let mut response_post = format_post_response(post);
            if let serde_json::Value::Object(ref mut obj) = response_post {
                obj.insert("tags".to_string(), json!(tags));
                obj.insert("authors".to_string(), json!(authors));
            }
            
            (StatusCode::CREATED, Json(json!({ "posts": vec![response_post] }))).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to create post: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn edit_post(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Extension(auth): Extension<AdminAuthContext>,
    Json(payload): Json<PostCreatePayload>,
) -> impl IntoResponse {
    if payload.posts.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No post data provided"}] }))).into_response();
    }

    let input = &payload.posts[0];
    let post_service = PostService::new(state.db.clone());

    match post_service.update_post(&id, input.clone(), &state).await {
        Ok(post) => {
            // Record action
            let (actor_id, actor_type) = auth.actor();
            let _ = action_helpers::record_post_action(
                &state.db,
                &post.id,
                &actor_id,
                actor_type,
                ActionEvent::Edited,
                post.title.as_deref(),
            ).await;

            // Fetch tags and authors to include in response
            let tags = post_service.get_post_tags(&id).await.unwrap_or_default();
            let authors = post_service.get_post_authors(&id).await.unwrap_or_default();
            
            let mut response_post = format_post_response(post);
            if let serde_json::Value::Object(ref mut obj) = response_post {
                obj.insert("tags".to_string(), json!(tags));
                obj.insert("authors".to_string(), json!(authors));
            }
            
            Json(json!({ "posts": vec![response_post] })).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to update post: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

/// Form data endpoint - returns available tags and authors for post form population
/// GET /ghost/api/admin/posts/form-data
async fn get_form_data(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let post_service = PostService::new(state.db.clone());

    let tags = match post_service.get_all_tags().await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to fetch tags: {:?}", e);
            vec![]
        }
    };

    let authors = match post_service.get_all_authors().await {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("Failed to fetch users: {:?}", e);
            vec![]
        }
    };

    Json(json!({
        "tags": tags,
        "authors": authors
    }))
    .into_response()
}

async fn destroy_post(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let post_service = PostService::new(state.db.clone());
    match post_service.delete_post(&id).await {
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
            tracing::error!("Failed to delete post: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

/// Email preview endpoint - renders the post as it would appear in a newsletter email.
/// Returns raw HTML with Content-Type: text/html so you can view it directly in a browser.
/// GET /ghost/api/admin/posts/:id/email-preview
async fn email_preview(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    use crate::services::lexical_renderer::{render_lexical_with_options, RenderOptions};

    // 1. Fetch the post
    #[derive(sqlx::FromRow)]
    struct PreviewPostRow {
        title: Option<String>,
        slug: Option<String>,
        html: Option<String>,
        lexical: Option<String>,
        newsletter_id: Option<String>,
        feature_image: Option<String>,
        custom_excerpt: Option<String>,
        published_at: Option<chrono::NaiveDateTime>,
    }

    let post_result = sqlx::query_as!(
        PreviewPostRow,
        "SELECT title, slug, html, lexical, newsletter_id, feature_image, custom_excerpt, published_at FROM posts WHERE id = ?",
        id
    )
    .fetch_optional(&state.db)
    .await;

    let post = match post_result {
        Ok(Some(p)) => p,
        Ok(None) => return (StatusCode::NOT_FOUND, Html("<h1>Post not found</h1>".to_string())).into_response(),
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Html(format!("<h1>Error: {}</h1>", e))).into_response(),
    };

    // 2. Fetch newsletter settings (use the post's newsletter, or fall back to first newsletter)
    #[derive(sqlx::FromRow)]
    struct NewsletterRow {
        name: String,
        header_image: Option<String>,
        show_header_icon: i8,
        show_header_title: i8,
        show_header_name: i8,
        show_post_title_section: i8,
        title_alignment: String,
        show_excerpt: i8,
        show_feature_image: i8,
        body_font_category: String,
        show_comment_cta: i8,
        show_subscription_details: i8,
        footer_content: Option<String>,
        show_badge: i8,
    }

    let newsletter_result = if let Some(ref nid) = post.newsletter_id {
        sqlx::query_as::<_, NewsletterRow>(
            "SELECT name, header_image, show_header_icon, show_header_title, show_header_name, \
             show_post_title_section, title_font_category, title_alignment, show_excerpt, show_feature_image, \
             body_font_category, feedback_enabled, show_comment_cta, show_latest_posts, show_subscription_details, \
             footer_content, show_badge \
             FROM newsletters WHERE id = ?"
        )
        .bind(nid)
        .fetch_optional(&state.db)
        .await
    } else {
        sqlx::query_as::<_, NewsletterRow>(
            "SELECT name, header_image, show_header_icon, show_header_title, show_header_name, \
             show_post_title_section, title_font_category, title_alignment, show_excerpt, show_feature_image, \
             body_font_category, feedback_enabled, show_comment_cta, show_latest_posts, show_subscription_details, \
             footer_content, show_badge \
             FROM newsletters ORDER BY created_at ASC LIMIT 1"
        )
        .fetch_optional(&state.db)
        .await
    };

    let newsletter = match newsletter_result {
        Ok(Some(n)) => n,
        Ok(None) => return (StatusCode::NOT_FOUND, Html("<h1>No newsletter found. Create a newsletter first.</h1>".to_string())).into_response(),
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Html(format!("<h1>Error fetching newsletter: {}</h1>", e))).into_response(),
    };

    // 3. Build the email HTML (mirrors newsletter_service logic)
    let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());

    let post_slug = post.slug.unwrap_or_else(|| "post".to_string());
    let post_title = post.title.unwrap_or_else(|| "Untitled Post".to_string());
    let post_url = format!("{}/{}", ghost_url.trim_end_matches('/'), post_slug);
    let mut post_html = post.html.unwrap_or_default();

    // Re-render from lexical JSON with email target
    if let Some(ref lexical_json) = post.lexical {
        if !lexical_json.is_empty() {
            match render_lexical_with_options(
                lexical_json,
                RenderOptions {
                    target: "email".to_string(),
                    site_url: Some(ghost_url.clone()),
                    post_url: Some(post_url.clone()),
                    db_pool: Some(state.db.clone()),
                },
            ).await {
                Ok(result) => {
                    post_html = result.html;
                }
                Err(e) => {
                    tracing::warn!("Email preview: failed to re-render lexical: {}", e);
                }
            }
        }
    }

    // Replace __GHOST_URL__ placeholders with the actual GHOST_URL
    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');
    post_html = post_html.replace("__GHOST_URL__", ghost_url_base);

    // Absolutify relative URLs
    let src_regex = regex::Regex::new(r#"src="(/[^"]+)""#).unwrap();
    post_html = src_regex.replace_all(&post_html, |caps: &regex::Captures| {
        format!("src=\"{}{}\"", ghost_url_base, &caps[1])
    }).to_string();

    let href_regex = regex::Regex::new(r#"href="(/[^"]+)""#).unwrap();
    post_html = href_regex.replace_all(&post_html, |caps: &regex::Captures| {
        format!("href=\"{}{}\"", ghost_url_base, &caps[1])
    }).to_string();

    let make_absolute = |url: Option<String>| -> Option<String> {
        url.map(|u| if u.starts_with("http") { u } else { format!("{}/{}", ghost_url_base, u.trim_start_matches('/')) })
    };

    let header_image = make_absolute(newsletter.header_image.clone().map(|i: String| i.replace("__GHOST_URL__", "")));
    let feature_image = make_absolute(post.feature_image.clone());
    let site_icon = make_absolute(state.settings.get_string("icon").await.ok().flatten());

    // 4. Build template data
    let data = serde_json::json!({
        "newsletter": {
            "name": newsletter.name,
            "showPostTitleSection": newsletter.show_post_title_section != 0,
            "showExcerpt": newsletter.show_excerpt != 0,
            "showCommentCta": newsletter.show_comment_cta != 0,
            "showSubscriptionDetails": newsletter.show_subscription_details != 0,
        },
        "post": {
            "title": post_title,
            "url": post_url.clone(),
            "customExcerpt": post.custom_excerpt,
            "feature_image": feature_image,
            "feature_image_alt": Option::<String>::None,
            "feature_image_caption": Option::<String>::None,
            "authors": "Preview Author",
            "publishedAt": post.published_at.map(|d| d.format("%d %b %Y").to_string()).unwrap_or_else(|| "Not yet published".to_string()),
            "commentUrl": format!("{}#comments", post_url),
        },
        "html": post_html,
        "headerImage": header_image,
        "siteIconUrl": site_icon,
        "showHeaderIcon": newsletter.show_header_icon != 0,
        "showHeaderTitle": newsletter.show_header_title != 0,
        "showHeaderName": newsletter.show_header_name != 0,
        "showFeatureImage": newsletter.show_feature_image != 0,
        "classes": {
            "title": format!("post-title {}", newsletter.title_alignment),
            "titleLink": "post-title-link",
            "excerpt": "post-excerpt",
            "meta": "post-meta",
            "body": if newsletter.body_font_category == "sans_serif" { "post-content-sans-serif".to_string() } else { "post-content".to_string() },
        },
        "paywall": false,
        "footerContent": newsletter.footer_content,
        "year": chrono::Utc::now().format("%Y").to_string(),
        "showBadge": newsletter.show_badge != 0,
        "preheader": post_title,
    });

    // 5. Render through the newsletter template
    let email_html = crate::render_template(&state, "admin/templates/email/newsletter", data, None, None, None
    ).await;

    // 6. Fill in sample member placeholders
    let preview_html = email_html
        .replace("%%{name, \"not provided\"}%%", "Preview Reader")
        .replace("%%{email}%%", "preview@example.com")
        .replace("%%{created_at}%%", "01 Jan 2024")
        .replace("%%{manage_account_url}%%", &format!("{}/#/portal/account", ghost_url))
        .replace("%%{unsubscribe_url}%%", &format!("{}/unsubscribe?email=preview@example.com", ghost_url))
        .replace("%%{status}%%", "free")
        .replace("%%{status_text}%%", "Thanks for being a subscriber!")
        .replace("%%{name_class}%%", "");

    Html(preview_html).into_response()
}

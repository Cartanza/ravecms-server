//! Admin posts route - Post management.
//! 
//! Handles post listing and editor pages.

use crate::models::*;
use crate::render_template;
use crate::services::html_to_lexical::{html_to_lexical, strip_html_to_plaintext};
use crate::services::lexical_renderer::{LexicalRenderer, RenderOptions};
use crate::services::post_service::{OrderBy, PostService};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

async fn regenerate_html_from_lexical(db_pool: &sqlx::MySqlPool, lexical: &str) -> (Option<String>, Option<String>) {
    if lexical.is_empty() {
        return (None, None);
    }
    
    let renderer = LexicalRenderer::new();
    let options = RenderOptions {
        db_pool: Some(db_pool.clone()),
        ..Default::default()
    };
    match renderer.render(lexical, options).await {
        Ok(result) => (Some(result.html), Some(result.plaintext)),
        Err(e) => {
            eprintln!("Error rendering lexical: {}", e);
            (None, None)
        }
    }
}

fn generate_lexical_and_plaintext(html: &str) -> (Option<String>, Option<String>) {
    if html.is_empty() {
        return (None, None);
    }
    
    let lexical = html_to_lexical(html);
    let plaintext = strip_html_to_plaintext(html);
    
    (Some(lexical), Some(plaintext))
}

async fn get_ai_enabled(state: &Arc<AppState>) -> bool {
    let openai_api_key = state.settings.get_string("openai_api_key").await.unwrap_or(None);
    let openai_text_model = state.settings.get_string("openai_text_model").await.unwrap_or(None);
    let openai_image_model = state.settings.get_string("openai_image_model").await.unwrap_or(None);

    openai_api_key.filter(|s| !s.is_empty()).is_some()
        && openai_text_model.filter(|s| !s.is_empty()).is_some()
        && openai_image_model.filter(|s| !s.is_empty()).is_some()
}

fn post_entry_to_json(post: PostEntry) -> serde_json::Value {
    let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    // Replace __GHOST_URL__ tokens with actual URL in lexical JSON so the editor can render images
    let lexical = post.lexical.map(|l| l.replace("__GHOST_URL__", ghost_url_base));
    // Same for feature_image and html
    let feature_image = post.feature_image.map(|f| f.replace("__GHOST_URL__", ghost_url_base));
    let html = post.html.map(|h| h.replace("__GHOST_URL__", ghost_url_base));
    let feature_image_alt = post.feature_image_alt.map(|a| a.replace("__GHOST_URL__", ghost_url_base));
    let feature_image_caption = post.feature_image_caption.map(|c| c.replace("__GHOST_URL__", ghost_url_base));

    json!({
        "id": post.id,
        "uuid": post.uuid,
        "title": post.title,
        "slug": post.slug,
        "html": html,
        "comment_id": post.comment_id,
        "feature_image": feature_image,
        "featured": post.featured,
        "type": post.r#type,
        "status": post.status,
        "locale": post.locale,
        "visibility": post.visibility,
        "email_recipient_filter": post.email_recipient_filter,
        "created_at": post.created_at,
        "created_by": post.created_by,
        "updated_at": post.updated_at,
        "updated_by": post.updated_by,
        "published_at": post.published_at,
        "published_by": post.published_by,
        "custom_excerpt": post.custom_excerpt,
        "codeinjection_head": post.codeinjection_head,
        "codeinjection_foot": post.codeinjection_foot,
        "custom_template": post.custom_template,
        "canonical_url": post.canonical_url,
        "newsletter_id": post.newsletter_id,
        "show_title_and_feature_image": post.show_title_and_feature_image,
        "feature_image_alt": feature_image_alt,
        "feature_image_caption": feature_image_caption,
        "authors": post.authors.iter().map(|a| json!({
            "id": a.id,
            "name": a.name,
            "slug": a.slug,
            "email": a.email,
            "profile_image": a.profile_image,
            "cover_image": a.cover_image,
            "bio": a.bio,
            "website": a.website,
            "location": a.location,
            "facebook": a.facebook,
            "twitter": a.twitter,
            "meta_title": a.meta_title,
            "meta_description": a.meta_description,
            "status": a.status,
            "url": a.url
        })).collect::<Vec<_>>(),
        "tags": post.tags.iter().map(|t| json!({
            "id": t.id,
            "name": t.name,
            "slug": t.slug,
            "description": t.description,
            "feature_image": t.feature_image,
            "visibility": t.visibility,
            "og_image": t.og_image,
            "og_title": t.og_title,
            "og_description": t.og_description,
            "twitter_image": t.twitter_image,
            "twitter_title": t.twitter_title,
            "twitter_description": t.twitter_description,
            "meta_title": t.meta_title,
            "meta_description": t.meta_description,
            "accent_color": t.accent_color,
            "codeinjection_head": t.codeinjection_head,
            "codeinjection_foot": t.codeinjection_foot,
            "canonical_url": t.canonical_url,
            "created_at": t.created_at,
            "updated_at": t.updated_at
        })).collect::<Vec<_>>(),
        "url": post.url,
        "access": post.access,
        "lexical": lexical,
        "plaintext": post.plaintext
    })
}

#[derive(Deserialize)]
pub struct PostEditorParams {
    id: String,
}

#[derive(Deserialize, Debug)]
pub struct PostFormData {
    pub title: String,
    pub slug: Option<String>,
    pub html: Option<String>,
    pub lexical: Option<String>,
    pub custom_excerpt: Option<String>,
    pub status: String,
    pub visibility: String,
    pub feature_image: Option<String>,
    pub feature_image_alt: Option<String>,
    pub feature_image_caption: Option<String>,
    pub post_type: Option<String>,
    pub published_at: Option<String>,
    pub tags_list: Option<String>,
    pub authors_list: Option<String>,
    pub newsletter_id: Option<String>,
    pub codeinjection_head: Option<String>,
    pub codeinjection_foot: Option<String>,
}

pub async fn update_post(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(params): Path<PostEditorParams>,
    axum::extract::Form(form): axum::extract::Form<PostFormData>,
) -> impl IntoResponse {
    let mut id = params.id.clone();
    let is_new = id == "new";

    let tags: Vec<String> = form.tags_list.as_ref().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
    let authors: Vec<String> = form.authors_list.as_ref().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();

    // Replace site URL with __GHOST_URL__ token for portability
    let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    let lexical_for_storage = form.lexical.as_ref().map(|l| l.replace(ghost_url_base, "__GHOST_URL__"));
    let feature_image_for_storage = form.feature_image.as_ref()
        .map(|f| f.replace(ghost_url_base, "__GHOST_URL__"));

    let feature_image_alt_for_storage = form.feature_image_alt.as_ref()
        .map(|a| a.replace(ghost_url_base, "__GHOST_URL__"));
        
    let feature_image_caption_for_storage = form.feature_image_caption.as_ref()
        .map(|c| c.replace(ghost_url_base, "__GHOST_URL__"));

    // Determine content fields (shared logic)
    let (html, lexical, _plaintext) = if let Some(ref l) = lexical_for_storage {
        let (h, p) = regenerate_html_from_lexical(&state.db, l).await;
        (h, lexical_for_storage.clone(), p)
    } else if let Some(ref h) = form.html {
        let (l, p) = generate_lexical_and_plaintext(h);
        (form.html.clone(), l, p)
    } else {
        (form.html.clone(), None, None)
    };

    let post_input = PostInput {
        title: Some(form.title),
        slug: form.slug.filter(|s| !s.is_empty()),
        html,
        lexical,
        status: Some(form.status),
        featured: None, // Not in form
        feature_image: feature_image_for_storage,
        feature_image_alt: feature_image_alt_for_storage,
        feature_image_caption: feature_image_caption_for_storage,
        custom_excerpt: form.custom_excerpt,
        visibility: Some(form.visibility),
        published_at: form.published_at.filter(|s| !s.is_empty()),
        tags: Some(tags),
        authors: Some(authors),
        newsletter_id: form.newsletter_id,
        post_type: form.post_type.clone(),
        codeinjection_head: form.codeinjection_head,
        codeinjection_foot: form.codeinjection_foot,
    };

    let post_service = PostService::new(state.db.clone());

    let result = if is_new {
        match post_service.create_post(post_input).await {
            Ok(post) => {
                id = post.id.clone();
                Ok(())
            }
            Err(e) => {
                eprintln!("Error creating post: {:?}", e);
                Err(())
            }
        }
    } else {
        match post_service.update_post(&id, post_input, &state).await {
            Ok(_) => Ok(()),
            Err(e) => {
                eprintln!("Error updating post: {:?}", e);
                Err(())
            }
        }
    };

    if result.is_err() {
        // On error, redirect back to edit
        return edit_post(State(state), Path(PostEditorParams { id: if is_new { "new".to_string() } else { id } }), headers).await.into_response();
    }

    // Return the updated editor view
    let mut h = HeaderMap::new();
    h.insert("hx-request", "true".parse().unwrap());
    let mut response = edit_post(State(state.clone()), Path(PostEditorParams { id: id.clone() }), h).await.into_response();
    
    if is_new {
        let push_url = if form.post_type.as_deref() == Some("page") {
            format!("/ghost/page/{}/edit", id)
        } else {
            format!("/ghost/posts/{}/edit", id)
        };
        response.headers_mut().insert("HX-Push-Url", push_url.parse().unwrap());
    }
    
    response.headers_mut().insert("HX-Trigger", "postUpdated".parse().unwrap());
    response
}

pub async fn edit_post(
    State(state): State<Arc<AppState>>,
    Path(params): Path<PostEditorParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    // Fetch post data using PostService
    let post_data = if params.id != "new" {
        match PostService::new(state.db.clone()).get_post_by_id(&params.id).await {
            Ok(Some(post_entry)) => {
                // Convert PostEntry to JSON format expected by template
                Some(post_entry_to_json(post_entry))
            }
            _ => None,
        }
    } else {
        None
    };
    
    let post_service = PostService::new(state.db.clone());
    
    let all_tags = match post_service.get_all_tags().await {
        Ok(t) => t,
        Err(_) => vec![],
    };
    
    let all_authors = match post_service.get_all_authors().await {
        Ok(a) => a,
        Err(_) => vec![],
    };
    
    let ai_enabled = get_ai_enabled(&state).await;
    
    let all_newsletters = match crate::services::newsletter_service::AdminNewsletterService::new(state.db.clone()).get_all_newsletters().await {
        Ok(n) => n,
        Err(_) => vec![],
    };
    
    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/posts/editor"
    } else {
        "admin/templates/posts/editor_index"
    };
    
    if let Some(post) = post_data {
        let tags = post["tags"].as_array().unwrap_or(&vec![]).iter().map(|v| v["name"].as_str().unwrap_or("").to_string()).collect::<Vec<String>>();
        let post_authors = post["authors"].as_array().unwrap_or(&vec![]).iter().map(|v| v["name"].as_str().unwrap_or("").to_string()).collect::<Vec<String>>();
        
        let data = json!({
            "post": post,
            "is_edit": true,
            "post_id": params.id,
            "is_editor": true,
            "ai_enabled": ai_enabled,
            "tags": tags,
            "post_authors": post_authors,
            "all_tags": all_tags,
            "all_authors": all_authors,
            "all_newsletters": all_newsletters,
        });

        let rendered = render_template(&state, template, data, None, None, None).await;
        Html(rendered)
    } else {
        let is_new = params.id == "new";
        let data = json!({
            "error": if is_new { None } else { Some("Post not found") },
            "post": null,
            "post_id": params.id,
            "is_edit": !is_new,
            "is_editor": true,
            "ai_enabled": ai_enabled,
            "all_tags": all_tags,
            "all_authors": all_authors,
            "all_newsletters": all_newsletters,
        });

        let rendered = render_template(&state, template, data, None, None, None).await;
        Html(rendered)
    }
}

pub async fn new_post(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    uri: axum::http::Uri,
) -> impl IntoResponse {
    let default_type = if uri.path().contains("/page") { "page" } else { "post" };
    
    let post_service = PostService::new(state.db.clone());
    
    let all_tags = match post_service.get_all_tags().await {
        Ok(t) => t,
        Err(_) => vec![],
    };
    
    let all_authors = match post_service.get_all_authors().await {
        Ok(a) => a,
        Err(_) => vec![],
    };
    
    let ai_enabled = get_ai_enabled(&state).await;
    
    let all_newsletters = match crate::services::newsletter_service::AdminNewsletterService::new(state.db.clone()).get_all_newsletters().await {
        Ok(n) => n,
        Err(_) => vec![],
    };
    
    let data = json!({
        "post": null,
        "is_edit": false,
        "default_type": default_type,
        "is_editor": true,
        "ai_enabled": ai_enabled,
        "all_tags": all_tags,
        "all_authors": all_authors,
        "all_newsletters": all_newsletters,
    });
    
    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/posts/editor"
    } else {
        "admin/templates/posts/editor_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

#[derive(Deserialize, Default)]
pub struct PostFilters {
    #[serde(rename = "type")]
    pub filter_type: Option<String>,
    pub page: Option<u32>,
    pub search: Option<String>,
}

const POSTS_PER_PAGE: u32 = 30;

pub async fn list_posts(
    State(state): State<Arc<AppState>>,
    Query(filters): Query<PostFilters>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let filter = filters.filter_type.as_deref().unwrap_or("all");
    let page = filters.page.unwrap_or(1).max(1);
    let search = filters.search.as_deref().unwrap_or("").trim();
    let offset = (page - 1) * POSTS_PER_PAGE;
    
    // Map filter types to PostService parameters
    let (order_by, filter_str) = match filter {
        "published" => (
            Some(OrderBy { name: "published_at".to_string(), direction: "desc".to_string() }),
            Some("status:published".to_string())
        ),
        "scheduled" => (
            Some(OrderBy { name: "published_at".to_string(), direction: "asc".to_string() }),
            Some("status:scheduled".to_string())
        ),
        "draft" => (
            Some(OrderBy { name: "updated_at".to_string(), direction: "desc".to_string() }),
            Some("status:draft".to_string())
        ),
        _ => (
            Some(OrderBy { name: "created_at".to_string(), direction: "desc".to_string() }),
            None
        ),
    };

    // Add title search filter if present
    let combined_filter = if !search.is_empty() {
        let title_filter = format!("title:~'{}'", search.replace('\'', "''"));
        match filter_str {
            Some(f) => Some(format!("{}+{}", f, title_filter)),
            None => Some(title_filter),
        }
    } else {
        filter_str
    };

    let post_service = PostService::new(state.db.clone());

    // Get total count for pagination
    let total_count = post_service
        .get_posts_total("post", combined_filter.as_deref())
        .await
        .unwrap_or(0);

    let total_pages = if total_count == 0 { 1 } else { (total_count + POSTS_PER_PAGE - 1) / POSTS_PER_PAGE };

    // Fetch posts using PostService with offset
    let posts_result = post_service
        .get_posts(POSTS_PER_PAGE, offset, order_by, combined_filter.as_deref())
        .await;
    
    let posts = match posts_result {
        Ok(post_entries) => {
            // Convert PostEntry to JSON format expected by template
            post_entries.into_iter()
                .map(|entry| post_entry_to_json(entry))
                .collect::<Vec<_>>()
        }
        Err(e) => {
            eprintln!("Error fetching posts: {:?}", e);
            vec![]
        }
    };
    
    let post_count = posts.len();

    // Build base URL for pagination links
    let mut base_params = vec![];
    if filter != "all" {
        base_params.push(format!("type={}", filter));
    }
    if !search.is_empty() {
        base_params.push(format!("search={}", search));
    }
    let base_url = if base_params.is_empty() {
        "/ghost/posts".to_string()
    } else {
        format!("/ghost/posts?{}", base_params.join("&"))
    };

    let prev_url = if page > 1 {
        let mut params = base_params.clone();
        params.push(format!("page={}", page - 1));
        Some(format!("/ghost/posts?{}", params.join("&")))
    } else {
        None
    };

    let next_url = if page < total_pages {
        let mut params = base_params.clone();
        params.push(format!("page={}", page + 1));
        Some(format!("/ghost/posts?{}", params.join("&")))
    } else {
        None
    };

    // Build page numbers for pagination display
    let page_numbers: Vec<serde_json::Value> = (1..=total_pages).map(|p| {
        let mut params = base_params.clone();
        params.push(format!("page={}", p));
        let url = format!("/ghost/posts?{}", params.join("&"));
        json!({
            "number": p,
            "url": url,
            "is_current": p == page
        })
    }).collect();

    let data = json!({
        "posts": posts,
        "post_count": post_count,
        "filter": filter,
        "is_all": filter == "all",
        "is_published": filter == "published",
        "is_scheduled": filter == "scheduled",
        "is_draft": filter == "draft",
        "search": search,
        "page": page,
        "total_pages": total_pages,
        "total_count": total_count,
        "has_prev": page > 1,
        "has_next": page < total_pages,
        "prev_url": prev_url,
        "next_url": next_url,
        "page_numbers": page_numbers,
        "base_url": base_url,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/posts/list"
    } else {
        "admin/templates/posts/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}


pub async fn delete_post(
    State(state): State<Arc<AppState>>,
    Path(params): Path<PostEditorParams>,
) -> impl IntoResponse {
    let post_service = PostService::new(state.db.clone());
    let id = params.id;
    
    // Check if it's a page or post to redirect correctly
    let post_type = match sqlx::query!("SELECT type FROM posts WHERE id = ?", id)
        .fetch_optional(&state.db)
        .await
    {
        Ok(Some(row)) => row.r#type,
        _ => "post".to_string(),
    };

    let result = if post_type == "page" {
        post_service.delete_page(&id).await
    } else {
        post_service.delete_post(&id).await
    };

    if let Err(e) = result {
        eprintln!("Error deleting {}: {:?}", post_type, e);
        return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "Error deleting post").into_response();
    }

    let redirect_url = if post_type == "page" { "/ghost/pages" } else { "/ghost/posts" };
    
    let mut headers = HeaderMap::new();
    headers.insert("HX-Redirect", redirect_url.parse().unwrap());
    (headers, "").into_response()
}

pub async fn copy_post(
    State(state): State<Arc<AppState>>,
    Path(params): Path<PostEditorParams>,
) -> impl IntoResponse {
    let post_service = PostService::new(state.db.clone());
    let id = params.id;

    match post_service.copy_post(&id).await {
        Ok(new_post) => {
            let redirect_url = format!("/ghost/posts/{}/edit", new_post.id);
            let mut headers = HeaderMap::new();
            headers.insert("HX-Redirect", redirect_url.parse().unwrap());
            (headers, "").into_response()
        }
        Err(e) => {
            eprintln!("Error duplicating post: {:?}", e);
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "Error duplicating post").into_response()
        }
    }
}

#[derive(serde::Deserialize)]
pub struct BulkPostActionRequest {
    pub ids: Vec<String>,
}

pub async fn bulk_publish_posts_or_pages(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(payload): axum::extract::Json<BulkPostActionRequest>,
) -> impl IntoResponse {
    let service = PostService::new(state.db.clone());

    match service.bulk_publish_posts_or_pages(&payload.ids).await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to bulk publish: {}", e),
        ).into_response(),
    }
}

pub async fn bulk_unpublish_posts_or_pages(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(payload): axum::extract::Json<BulkPostActionRequest>,
) -> impl IntoResponse {
    let service = PostService::new(state.db.clone());

    match service.bulk_unpublish_posts_or_pages(&payload.ids).await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to bulk unpublish: {}", e),
        ).into_response(),
    }
}

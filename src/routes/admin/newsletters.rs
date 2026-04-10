use crate::models::*;
use crate::render_template;
use crate::services::newsletter_service::AdminNewsletterService;
use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::{Html, IntoResponse},
};
use serde_json::json;
use std::sync::Arc;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct NewsletterQuery {
    pub status: Option<String>,
}

pub async fn list_newsletters(
    State(state): State<Arc<AppState>>,
    Query(query): Query<NewsletterQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let status = query.status.unwrap_or_else(|| "active".to_string());
    let newsletter_service = AdminNewsletterService::new(state.db.clone());
    
    let newsletters = newsletter_service.get_newsletters(&status).await.unwrap_or_default();

    let view_newsletters: Vec<_> = newsletters.into_iter().map(|n| {
        json!({
            "id": n.id,
            "name": n.name,
            "description": n.description,
            "status": n.status,
            "subscribers": 3,
            "delivered": 2,
        })
    }).collect();

    let data = json!({
        "newsletters": view_newsletters,
        "is_active": status == "active",
        "is_archived": status == "archived",
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/newsletters/list"
    } else {
        "admin/templates/newsletters/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

#[derive(Deserialize, Clone, Debug)]
pub struct NewsletterFormData {
    pub name: String,
    pub description: Option<String>,
    pub sender_name: Option<String>,
    pub sender_email: Option<String>,
    pub sender_reply_to: Option<String>,
    pub subscribe_on_signup: Option<String>,
    pub header_image: Option<String>,
    pub show_header_icon: Option<String>,
    pub show_header_title: Option<String>,
    pub show_header_name: Option<String>,
    pub show_post_title_section: Option<String>,
    pub title_font_category: Option<String>,
    pub title_alignment: Option<String>,
    pub show_excerpt: Option<String>,
    pub show_feature_image: Option<String>,
    pub body_font_category: Option<String>,
    pub feedback_enabled: Option<String>,
    pub show_comment_cta: Option<String>,
    pub show_latest_posts: Option<String>,
    pub show_subscription_details: Option<String>,
    pub footer_content: Option<String>,
    pub show_badge: Option<String>,
}

pub async fn edit_newsletter(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let newsletter_service = AdminNewsletterService::new(state.db.clone());
    let newsletter = newsletter_service.get_newsletter(&id).await.unwrap_or(None);

    let data = json!({
        "newsletter": newsletter.map(|n| {
            json!({
                "id": n.id,
                "name": n.name,
                "description": n.description,
                "sender_name": n.sender_name,
                "sender_email": n.sender_email,
                "sender_reply_to": n.sender_reply_to,
                "subscribe_on_signup": n.subscribe_on_signup != 0,
                "status": n.status,
                "header_image": n.header_image.map(|i| i.replace("__GHOST_URL__", "")),
                "show_header_icon": n.show_header_icon != 0,
                "show_header_title": n.show_header_title != 0,
                "show_header_name": n.show_header_name != 0,
                "show_post_title_section": n.show_post_title_section != 0,
                "title_font_category": n.title_font_category,
                "title_alignment": n.title_alignment,
                "show_excerpt": n.show_excerpt != 0,
                "show_feature_image": n.show_feature_image != 0,
                "body_font_category": n.body_font_category,
                "feedback_enabled": n.feedback_enabled != 0,
                "show_comment_cta": n.show_comment_cta != 0,
                "show_latest_posts": n.show_latest_posts != 0,
                "show_subscription_details": n.show_subscription_details != 0,
                "footer_content": n.footer_content,
                "show_badge": n.show_badge != 0,
            })
        }),
        "is_editor": true,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/newsletters/edit"
    } else {
        "admin/templates/newsletters/edit_layout"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn update_newsletter(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
    axum::extract::Form(form): axum::extract::Form<NewsletterFormData>,
) -> impl IntoResponse {
    let subscribe_val = if form.subscribe_on_signup.as_deref() == Some("on") { 1 } else { 0 };
    let is_on = |v: &Option<String>| if v.as_deref() == Some("on") { 1 } else { 0 };
    let newsletter_service = AdminNewsletterService::new(state.db.clone());

    if id == "new" {
        let new_id = newsletter_service.create_newsletter(
            &form.name,
            form.description.as_deref(),
            form.sender_name.as_deref(),
            form.sender_email.as_deref(),
            form.sender_reply_to.as_deref().or(Some("newsletter")),
            subscribe_val,
            form.header_image.as_deref(),
            is_on(&form.show_header_icon),
            is_on(&form.show_header_title),
            is_on(&form.show_header_name),
            is_on(&form.show_post_title_section),
            form.title_font_category.as_deref().unwrap_or("sans_serif"),
            form.title_alignment.as_deref().unwrap_or("center"),
            is_on(&form.show_excerpt),
            is_on(&form.show_feature_image),
            form.body_font_category.as_deref().unwrap_or("sans_serif"),
            is_on(&form.feedback_enabled),
            is_on(&form.show_comment_cta),
            is_on(&form.show_latest_posts),
            is_on(&form.show_subscription_details),
            form.footer_content.as_deref(),
            is_on(&form.show_badge),
        ).await.unwrap_or_default();

        let mut response = edit_newsletter(State(state), axum::extract::Path(new_id.clone()), headers).await.into_response();
        response.headers_mut().insert("HX-Push-Url", format!("/ghost/newsletters/{}/edit", new_id).parse().unwrap());
        response.headers_mut().insert("HX-Trigger", "newsletterUpdated".parse().unwrap());
        return response;
    }

    let _ = newsletter_service.update_newsletter(
        &id,
        &form.name,
        form.description.as_deref(),
        form.sender_name.as_deref(),
        form.sender_email.as_deref(),
        form.sender_reply_to.as_deref().or(Some("newsletter")),
        subscribe_val,
        form.header_image.as_deref(),
        is_on(&form.show_header_icon),
        is_on(&form.show_header_title),
        is_on(&form.show_header_name),
        is_on(&form.show_post_title_section),
        form.title_font_category.as_deref().unwrap_or("sans_serif"),
        form.title_alignment.as_deref().unwrap_or("center"),
        is_on(&form.show_excerpt),
        is_on(&form.show_feature_image),
        form.body_font_category.as_deref().unwrap_or("sans_serif"),
        is_on(&form.feedback_enabled),
        is_on(&form.show_comment_cta),
        is_on(&form.show_latest_posts),
        is_on(&form.show_subscription_details),
        form.footer_content.as_deref(),
        is_on(&form.show_badge),
    ).await;

    let mut response = edit_newsletter(State(state), axum::extract::Path(id), headers).await.into_response();
    response.headers_mut().insert("HX-Trigger", "newsletterUpdated".parse().unwrap());
    response
}

pub async fn archive_newsletter(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> impl IntoResponse {
    let newsletter_service = AdminNewsletterService::new(state.db.clone());
    
    let _ = newsletter_service.archive_newsletter(&id).await;

    let mut h = HeaderMap::new();
    h.insert("hx-request", "true".parse().unwrap());
    
    let mut response = list_newsletters(State(state), axum::extract::Query(NewsletterQuery { status: Some("active".to_string()) }), h).await.into_response();
    response.headers_mut().insert("HX-Push-Url", "/ghost/newsletters".parse().unwrap());
    response
}

//! Admin members route - Member management.
//! 
//! Handles member listing and management pages.

use crate::models::*;
use crate::render_template;
use crate::services::member_service::AdminMemberService;
use crate::services::jwt_service::JwtService;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Json},
};
use serde_json::json;
use std::sync::Arc;

pub async fn list_members(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let member_service = AdminMemberService::new(state.db.clone());
    
    let members = member_service.get_members(50).await.unwrap_or_default();

    let data = json!({
        "members": members,
        "member_count": members.len(),
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/members/list"
    } else {
        "admin/templates/members/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

#[derive(serde::Deserialize, Clone, Debug)]
pub struct MemberFormData {
    pub name: Option<String>,
    pub email: String,
    pub status: String,
}

pub async fn edit_member(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let member_service = AdminMemberService::new(state.db.clone());
    
    let member = member_service.get_member_by_id(&id).await.unwrap_or(None);

    let data = json!({
        "member": member,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/members/edit"
    } else {
        "admin/templates/members/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn update_member(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    axum::extract::Form(form): axum::extract::Form<MemberFormData>,
) -> impl IntoResponse {
    let member_service = AdminMemberService::new(state.db.clone());
    
    if id == "new" {
        let new_id = match member_service.create_member(form.name.clone(), form.email.clone(), form.status.clone()).await {
            Ok(id) => id,
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Failed to create member: {}", e),
                )
                    .into_response();
            }
        };

        let mut h = HeaderMap::new();
        h.insert("hx-request", "true".parse().unwrap());
        let mut response = edit_member(State(state), axum::extract::Path(new_id.clone()), h).await.into_response();
        response.headers_mut().insert("HX-Push-Url", format!("/ghost/members/{}", new_id).parse().unwrap());
        response.headers_mut().insert("HX-Trigger", "memberUpdated".parse().unwrap());
        return response;
    }

    match member_service.update_member(&id, form.name, form.email, form.status).await {
        Ok(_) => {
            let mut h = HeaderMap::new();
            h.insert("hx-request", "true".parse().unwrap());
            let mut response = edit_member(State(state), axum::extract::Path(id), h).await.into_response();
            response.headers_mut().insert("HX-Trigger", "memberUpdated".parse().unwrap());
            response
        },
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to update member: {}", e),
        )
            .into_response(),
    }
}

/// Generate an impersonation magic link for a member.
/// Returns JSON with the sign-in URL that can be sent to the member or used by admins.
pub async fn impersonate_member(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> impl IntoResponse {
    // 1. Look up member
    let member: Option<Member> = sqlx::query_as(
        "SELECT id, uuid, email, name, status, created_at FROM members WHERE id = ?"
    )
    .bind(&id)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let member = match member {
        Some(m) => m,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "Member not found" })),
            ).into_response();
        }
    };

    // 2. Get JWT secret (fail closed if missing or too short)
    let secret = match state
        .settings
        .get_string("theme_session_secret")
        .await
        .ok()
        .flatten()
    {
        Some(s) if s.len() >= 32 => s,
        _ => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Session secret is not configured" })),
            )
                .into_response();
        }
    };

    // 3. Create a 24-hour token
    let jwt_service = JwtService::new(secret);
    let token = match jwt_service.create_token(&member.id, &member.email, 86400) {
        Ok(t) => t,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Failed to generate token: {}", e) })),
            ).into_response();
        }
    };

    // 4. Construct sign-in URL
    let site_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let site_url = site_url.trim_end_matches('/');
    let site_url_with_slash = format!("{}/", site_url);
    let site_url_encoded = urlencoding::encode(&site_url_with_slash);
    let signin_url = format!(
        "{}/members?token={}&action=signin&r={}",
        site_url, token, site_url_encoded
    );

    Json(json!({
        "url": signin_url,
    })).into_response()
}

/// Delete a member.
pub async fn delete_member(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> impl IntoResponse {
    println!("DEBUG: delete_member called for id: {}", id);
    let member_service = AdminMemberService::new(state.db.clone());
    
    match member_service.delete_member(&id).await {
        Ok(_) => {
            let mut headers = HeaderMap::new();
            headers.insert("HX-Redirect", "/ghost/members".parse().unwrap());
            (StatusCode::NO_CONTENT, headers).into_response()
        },
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to delete member: {}", e),
        ).into_response(),
    }
}

//! Admin API: Invites management.
//! 
//! CRUD operations for staff user invitations.
//! 
//! # Endpoints
//! - `GET /invites` - List pending invites
//! - `POST /invites` - Create invite
//! - `DELETE /invites/{id}` - Delete invite

use crate::models::{AppState, Invite, User};
use axum::{
    routing::{delete, get, post},
    extract::{Path, State},
    response::{IntoResponse, Json},
    Router,
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use tower_sessions::Session;
use chrono::Utc;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/invites", get(browse_invites))
        .route("/invites", post(add_invite))
        .route("/invites/{id}", delete(delete_invite))
}

async fn browse_invites(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let invites = sqlx::query_as!(
        Invite,
        r#"
        SELECT i.id, i.role_id, i.status, i.token, i.email, i.expires, i.created_at, i.created_by, i.updated_at, i.updated_by, r.name as role_name
        FROM invites i
        LEFT JOIN roles r ON i.role_id = r.id
        ORDER BY i.created_at DESC
        "#
    )
    .fetch_all(&state.db)
    .await;

    match invites {
        Ok(list) => Json(json!({ "invites": list })).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch invites: {:?}", e);
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

#[derive(Deserialize)]
struct AddInvitePayload {
    invites: Vec<InviteData>,
}

#[derive(Deserialize)]
struct InviteData {
    email: String,
    #[serde(rename = "roleId")]
    role_id: Option<String>,
    role_id_plain: Option<String>,
}

impl InviteData {
    fn get_role_id(&self) -> Option<&str> {
        self.role_id.as_deref().or(self.role_id_plain.as_deref())
    }
}

async fn add_invite(
    State(state): State<Arc<AppState>>,
    session: Session,
    Json(payload): Json<AddInvitePayload>,
) -> impl IntoResponse {
    let user_id = match session.get::<String>("user_id").await {
        Ok(Some(uid)) => uid,
        _ => return (axum::http::StatusCode::UNAUTHORIZED, Json(json!({ "errors": [{"message": "Not authenticated"}] }))).into_response(),
    };

    if payload.invites.is_empty() {
        return (axum::http::StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No invite data provided"}] }))).into_response();
    }

    let invite_data = &payload.invites[0];
    let email = invite_data.email.trim().to_lowercase();

    // Check staff limit from environment
    let limit = std::env::var("HOST_SETTINGS_LIMIT_STAFF")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);

    if limit > 0 {
        let user_count = sqlx::query!("SELECT COUNT(*) as count FROM users")
            .fetch_one(&state.db)
            .await
            .map(|r| r.count)
            .unwrap_or(0);

        let invite_count = sqlx::query!("SELECT COUNT(*) as count FROM invites")
            .fetch_one(&state.db)
            .await
            .map(|r| r.count)
            .unwrap_or(0);

        if (user_count + invite_count) >= limit {
            return (
                axum::http::StatusCode::FORBIDDEN,
                Json(json!({
                    "errors": [{
                        "message": format!("Your plan is limited to {} active staff users.", limit),
                        "type": "HostLimitError"
                    }]
                })),
            )
                .into_response();
        }
    }

    // Validate email
    if !email.contains('@') {
        return (axum::http::StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "errors": [{"message": "Please enter a valid email address."}] }))).into_response();
    }

    // Check if user with this email already exists
    let existing_user = sqlx::query!("SELECT id FROM users WHERE email = ?", email)
        .fetch_optional(&state.db)
        .await;

    if let Ok(Some(_)) = existing_user {
        return (axum::http::StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "errors": [{"message": "A user with that email address already exists."}] }))).into_response();
    }

    // Check if invite already exists
    let existing_invite = sqlx::query!("SELECT id FROM invites WHERE email = ?", email)
        .fetch_optional(&state.db)
        .await;

    if let Ok(Some(_)) = existing_invite {
        return (axum::http::StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "errors": [{"message": "A user with that email address was already invited."}] }))).into_response();
    }

    // Default role_id to Contributor if not specified, and block inviting the Owner role
    let role_id = match invite_data.get_role_id() {
        Some(rid) => {
            let role_name: Option<String> = sqlx::query_scalar("SELECT name FROM roles WHERE id = ?")
                .bind(rid)
                .fetch_optional(&state.db)
                .await
                .ok()
                .flatten();
            match role_name.as_deref() {
                Some("Owner") => {
                    return (
                        axum::http::StatusCode::FORBIDDEN,
                        Json(json!({ "errors": [{"message": "Cannot invite a user with the Owner role."}] })),
                    )
                        .into_response();
                }
                Some(_) => rid.to_string(),
                None => {
                    return (
                        axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                        Json(json!({ "errors": [{"message": "Invalid role specified."}] })),
                    )
                        .into_response();
                }
            }
        }
        None => {
            // Look up Contributor role by name
            let role = sqlx::query!("SELECT id FROM roles WHERE name = 'Contributor'")
                .fetch_optional(&state.db)
                .await;
            match role {
                Ok(Some(r)) => r.id,
                _ => return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Could not find default role"}] }))).into_response(),
            }
        }
    };

    let id = crate::models::generate_object_id();
    let now = Utc::now().naive_utc();
    let expires = Utc::now().timestamp_millis() + (7 * 24 * 60 * 60 * 1000); // 7 days
    let token = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        format!("{}|{}|{}", expires, email, uuid::Uuid::new_v4()),
    );

    let result = sqlx::query!(
        r#"
        INSERT INTO invites (id, role_id, status, token, email, expires, created_at, created_by)
        VALUES (?, ?, 'sent', ?, ?, ?, ?, ?)
        "#,
        id,
        role_id,
        token,
        email,
        expires,
        now,
        user_id
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            // Fetch sender (current user) details for the email
            let sender = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?")
                .bind(user_id)
                .fetch_optional(&state.db)
                .await
                .unwrap_or(None);
            
            let sender_name = sender.as_ref().and_then(|u| Some(u.name.clone())).unwrap_or_else(|| "Someone".to_string());
            let sender_email = sender.as_ref().map(|u| u.email.clone()).unwrap_or_default();
            
            // Get settings
            let site_title = state.settings.get_string("title").await.unwrap_or(Some("Ghost".to_string())).unwrap_or("Ghost".to_string());
            let site_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
            
            // Construct Link
            let encoded_token = urlencoding::encode(&token);
            let reset_link = format!("{}/ghost/signup?token={}", site_url.trim_end_matches('/'), encoded_token);
            
            let email_data = json!({
                "blogName": site_title,
                "invitedByName": sender_name,
                "invitedByEmail": sender_email,
                "resetLink": reset_link,
                "siteUrl": site_url,
                "recipientEmail": email
            });

            // Send Email
            let mail_service = state.mailer.clone();
            let subject = format!("{} has invited you to join {}", sender_name, site_title);
            
            // Render template
            let render_result = state.hbs.read().await.render("emails/invite-user", &email_data);
            
            match render_result {
                Ok(html_body) => {
                    if let Err(e) = mail_service.send_email(&email, &subject, &html_body).await {
                         tracing::error!("Failed to send invite email: {:?}", e);
                         // Note: We still return success if the invite was created in DB, but log the error
                    }
                },
                Err(e) => {
                     tracing::error!("Failed to render invite email template: {:?}", e);
                }
            }

            // Return the invite with role name
            let invite = sqlx::query_as!(
                Invite,
                r#"SELECT i.id, i.role_id, i.status, i.token, i.email, i.expires, i.created_at, i.created_by, i.updated_at, i.updated_by, r.name as role_name 
                   FROM invites i 
                   LEFT JOIN roles r ON i.role_id = r.id
                   WHERE i.id = ?"#,
                id
            )
            .fetch_one(&state.db)
            .await;

            match invite {
                Ok(inv) => Json(json!({ "invites": [inv] })).into_response(),
                Err(e) => {
                    tracing::error!("Failed to fetch created invite: {:?}", e);
                    (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
                }
            }
        }
        Err(e) => {
            tracing::error!("Failed to create invite: {:?}", e);
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to create invite"}] }))).into_response()
        }
    }
}

async fn delete_invite(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let result = sqlx::query!("DELETE FROM invites WHERE id = ?", id)
        .execute(&state.db)
        .await;

    match result {
        Ok(r) => {
            if r.rows_affected() == 0 {
                (axum::http::StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Invite not found"}] }))).into_response()
            } else {
                (axum::http::StatusCode::NO_CONTENT, "").into_response()
            }
        }
        Err(e) => {
            tracing::error!("Failed to delete invite: {:?}", e);
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

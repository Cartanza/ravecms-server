//! Send magic link route - Email sign-in.
//! 
//! Handles sending magic link emails for member authentication.

use crate::models::{AppState, Member};
use crate::services::auth_service;
use crate::services::jwt_service::JwtService;
use crate::services::magic_link_service::MagicLinkService;
use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendMagicLinkRequest {
    pub email: String,
    pub email_type: String,
    pub name: Option<String>,
    pub _request_src: String,
    pub integrity_token: String,
    pub _auto_redirect: bool,
}

pub async fn send_magic_link(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SendMagicLinkRequest>,
) -> impl IntoResponse {
    // 1. Validate email (required, valid format)
    if payload.email.is_empty() {
        let error_response = json!({
            "errors": [{
                "message": "Email is required",
                "type": "BadRequestError",
                "property": "email"
            }]
        });
        return (StatusCode::BAD_REQUEST, Json(error_response)).into_response();
    }
    if payload.email.len() > 255 {
        let error_response = json!({
            "errors": [{
                "message": "Email too long",
                "type": "BadRequestError",
                "property": "email"
            }]
        });
        return (StatusCode::BAD_REQUEST, Json(error_response)).into_response();
    }
    if !crate::validation::validate_email(&payload.email) {
        let error_response = json!({
            "errors": [{
                "message": "Invalid email format",
                "type": "BadRequestError",
                "property": "email"
            }]
        });
        return (StatusCode::BAD_REQUEST, Json(error_response)).into_response();
    }

    // 2. Validate email_type (required, must be one of: signin, signup, subscribe)
    if payload.email_type.is_empty() {
        let error_response = json!({
            "errors": [{
                "message": "Email type is required",
                "type": "BadRequestError",
                "property": "email_type"
            }]
        });
        return (StatusCode::BAD_REQUEST, Json(error_response)).into_response();
    }
    const VALID_EMAIL_TYPES: &[&str] = &["signin", "signup", "subscribe"];
    if !VALID_EMAIL_TYPES.contains(&payload.email_type.as_str()) {
        let error_response = json!({
            "errors": [{
                "message": "Invalid email type",
                "type": "BadRequestError",
                "property": "email_type"
            }]
        });
        return (StatusCode::BAD_REQUEST, Json(error_response)).into_response();
    }

    // 3. Validate integrity token (required, format)
    if payload.integrity_token.is_empty() {
        return (StatusCode::BAD_REQUEST, "Integrity token required").into_response();
    }
    if !crate::validation::validate_integrity_token(&payload.integrity_token) {
        return (StatusCode::BAD_REQUEST, "Invalid integrity token format").into_response();
    }

    // 4. Validate integrity token (fail closed if secret is missing or token is invalid)
    let secret = match state
        .settings
        .get_string("theme_session_secret")
        .await
        .ok()
        .flatten()
    {
        Some(s) if s.len() >= 32 => s,
        _ => {
            tracing::error!("theme_session_secret is missing or too short; refusing magic link send");
            return (StatusCode::INTERNAL_SERVER_ERROR, "Server configuration error").into_response();
        }
    };
    if !auth_service::validate_integrity_token(&payload.integrity_token, &secret) {
        return (StatusCode::UNAUTHORIZED, "Invalid integrity token").into_response();
    }

    // Brute force protection (max 5 attempts, 1s initial delay)
    let brute_key = format!("magic-link-{}", payload.email);
    let (allowed, delay_ms) = state.brute_force_service.check_and_register(&brute_key, 5, 1000).await;
    if !allowed {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "errors": [{
                    "message": format!("Too many attempts. Please try again in {} seconds.", delay_ms / 1000),
                    "type": "TooManyRequestsError"
                }]
            }))
        ).into_response();
    }

    // 2. Check if member exists
    let member = sqlx::query_as::<_, Member>(
        "SELECT id, uuid, email, name, status, created_at FROM members WHERE email = ?",
    )
    .bind(&payload.email)
    .fetch_optional(&state.db)
    .await;

    match member {
        Ok(Some(m)) => {
            // 3. Send magic link (do not reset brute-force counter here so valid emails remain rate-limited)
            let site_title = state
                .settings
                .get_string("title")
                .await
                .ok()
                .flatten()
                .unwrap_or_else(|| "Ghost".to_string());
            let accent_color = state
                .settings
                .get_string("accent_color")
                .await
                .ok()
                .flatten()
                .unwrap_or_else(|| "#3eb0ef".to_string());

            let mail_service = &state.mailer;
            let jwt_service = JwtService::new(secret.clone());
            let site_url =
                std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
            let magic_link_service =
                MagicLinkService::new(mail_service, &jwt_service, site_url, state.hbs.clone());

            if let Err(e) = magic_link_service
                .send_magic_link(
                    &m.email,
                    &m.id,
                    &payload.email_type,
                    &site_title,
                    &accent_color,
                )
                .await
            {
                tracing::error!(error = %e, email = %payload.email, "Failed to send magic link");
                return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to send email").into_response();
            }

            StatusCode::CREATED.into_response()
        }
        Ok(None) => {
            // Member doesn't exist - for "signup" and "subscribe", verify signup access policy
            if payload.email_type == "signup" || payload.email_type == "subscribe" {
                let signup_access = state
                    .settings
                    .get_string("members_signup_access")
                    .await
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "none".to_string());
                if signup_access != "all" {
                    return (
                        StatusCode::FORBIDDEN,
                        Json(json!({ "errors": [{"message": "Signups are not enabled for this site."}] })),
                    )
                        .into_response();
                }

                let id = crate::models::generate_object_id();
                let uuid = Uuid::new_v4().to_string();
                let transient_id = Uuid::new_v4().to_string();
                let now = chrono::Utc::now().naive_utc();
                let name = payload.name.clone().unwrap_or_default();

                let insert_result = sqlx::query!(
                    "INSERT INTO members (id, uuid, transient_id, email, name, status, created_at, created_by) VALUES (?, ?, ?, ?, ?, 'free', ?, ?)",
                    id, uuid, transient_id, payload.email, name, now, "1"
                )
                .execute(&state.db)
                .await;

                match insert_result {
                    Ok(_) => {
                        // Log created event
                        let _ = state.member_events_service.log_created_event(&id, "portal", None).await;

                        // Send staff notification for new free signup
                        crate::services::staff_notifications::notify_free_signup(
                            &state,
                            &name,
                            &payload.email,
                            &id,
                        ).await;

                        // Sync Cartanza Customer
                        let _ = crate::services::member_service::sync_cartanza_customer(
                            &state,
                            &id,
                            &payload.email,
                            Some(&name),
                        ).await;

                        // Fetch the newly created member
                        let new_member = sqlx::query_as::<_, Member>(
                            "SELECT id, uuid, email, name, status, created_at FROM members WHERE id = ?",
                        )
                        .bind(&id)
                        .fetch_one(&state.db)
                        .await;

                        match new_member {
                            Ok(m) => {
                                // Reset brute force for this email
                                state.brute_force_service.reset(&brute_key).await;

                                // Send magic link
                                let site_title = state
                                    .settings
                                    .get_string("title")
                                    .await
                                    .ok()
                                    .flatten()
                                    .unwrap_or_else(|| "Ghost".to_string());
                                let accent_color = state
                                    .settings
                                    .get_string("accent_color")
                                    .await
                                    .ok()
                                    .flatten()
                                    .unwrap_or_else(|| "#3eb0ef".to_string());

                                let mail_service = &state.mailer;
                                let jwt_service = JwtService::new(secret.clone());
                                let site_url =
                                    std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
                                let magic_link_service =
                                    MagicLinkService::new(mail_service, &jwt_service, site_url, state.hbs.clone());

                                if let Err(e) = magic_link_service
                                    .send_magic_link(
                                        &m.email,
                                        &m.id,
                                        &payload.email_type,
                                        &site_title,
                                        &accent_color,
                                    )
                                    .await
                                {
                                    tracing::error!(error = %e, email = %payload.email, "Failed to send magic link for new member");
                                    return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to send email").into_response();
                                }

                                StatusCode::CREATED.into_response()
                            }
                            Err(e) => {
                                tracing::error!(error = %e, "Failed to fetch newly created member");
                                (StatusCode::INTERNAL_SERVER_ERROR, "Failed to create member").into_response()
                            }
                        }
                    }
                    Err(e) => {
                        // Check if member was created by another request (race condition)
                        if e.to_string().contains("Duplicate entry") {
                            // Member was created, try to fetch and send magic link
                            let existing_member = sqlx::query_as::<_, Member>(
                                "SELECT id, uuid, email, name, status, created_at FROM members WHERE email = ?",
                            )
                            .bind(&payload.email)
                            .fetch_one(&state.db)
                            .await;

                            match existing_member {
                                Ok(m) => {
                                    state.brute_force_service.reset(&brute_key).await;

                                    let site_title = state
                                        .settings
                                        .get_string("title")
                                        .await
                                        .ok()
                                        .flatten()
                                        .unwrap_or_else(|| "Ghost".to_string());
                                    let accent_color = state
                                        .settings
                                        .get_string("accent_color")
                                        .await
                                        .ok()
                                        .flatten()
                                        .unwrap_or_else(|| "#3eb0ef".to_string());

                                    let mail_service = &state.mailer;
                                    let jwt_service = JwtService::new(secret.clone());
                                    let site_url =
                                        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
                                    let magic_link_service =
                                        MagicLinkService::new(mail_service, &jwt_service, site_url, state.hbs.clone());

                                    if let Err(e) = magic_link_service
                                        .send_magic_link(
                                            &m.email,
                                            &m.id,
                                            &payload.email_type,
                                            &site_title,
                                            &accent_color,
                                        )
                                        .await
                                    {
                                        tracing::error!(error = %e, email = %payload.email, "Failed to send magic link after race condition");
                                        return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to send email").into_response();
                                    }

                                    StatusCode::CREATED.into_response()
                                }
                                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "Failed to create member").into_response(),
                            }
                        } else {
                            tracing::error!(error = %e, email = %payload.email, "Failed to create member");
                            (StatusCode::INTERNAL_SERVER_ERROR, "Failed to create member").into_response()
                        }
                    }
                }
            } else {
                // 4. Return 400 with specific Ghost error payload for signin
                let error_response = json!({
                    "errors": [
                        {
                            "message": "No member exists with this e-mail address. Please sign up first.",
                            "context": null,
                            "type": "BadRequestError",
                            "details": null,
                            "property": null,
                            "help": null,
                            "code": null,
                            "id": "69bbfdd0-ef52-11f0-8729-610e534bfc4d",
                            "ghostErrorCode": null
                        }
                    ]
                });
                (StatusCode::BAD_REQUEST, Json(error_response)).into_response()
            }
        }
        Err(e) => {
            tracing::error!(error = %e, "Database error in send_magic_link");
            (StatusCode::INTERNAL_SERVER_ERROR, "Database error").into_response()
        }
    }
}

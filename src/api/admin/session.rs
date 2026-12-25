//! Admin API: Session management.
//! 
//! Handles admin user login/logout sessions using tower-sessions.
//! 
//! # Endpoints
//! - `GET /session` - Get current session (check authentication)
//! - `POST /session` - Login (create session)
//! - `DELETE /session` - Logout (destroy session)

use axum::{
    routing::{get, post, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State},
    http::StatusCode,
};
use serde::{Deserialize};
use serde_json::{json};
use crate::models::{AppState, User};
use std::sync::Arc;
use tower_sessions::Session;
use bcrypt::verify;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/session", get(read_session))
        .route("/session", post(login))
        .route("/session", delete(logout))
}

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

async fn read_session(
    State(state): State<Arc<AppState>>,
    session: Session,
) -> impl IntoResponse {
    let user_id = match session.get::<String>("user_id").await {
        Ok(Some(id)) => id,
        _ => return (StatusCode::UNAUTHORIZED, Json(json!({ "errors": [{"message": "Not authenticated", "type": "UnauthorizedError"}] }))).into_response(),
    };

    let user = sqlx::query_as!(
        User,
        r#"
        SELECT id, name, slug, password, email, profile_image, cover_image, bio, website, location, facebook, twitter, meta_title, meta_description, status, last_seen,
               accessibility, tour, comment_notifications, free_member_signup_notification, paid_subscription_started_notification, paid_subscription_canceled_notification,
               mention_notifications, recommendation_notifications, milestone_notifications, donation_notifications, created_at, updated_at
        FROM users
        WHERE id = ?
        LIMIT 1
        "#,
        user_id
    )
    .fetch_optional(&state.db)
    .await;

    match user {
        Ok(Some(u)) => Json(json!({ "users": vec![u] })).into_response(),
        _ => (StatusCode::UNAUTHORIZED, Json(json!({ "errors": [{"message": "User not found", "type": "UnauthorizedError"}] }))).into_response(),
    }
}

async fn login(
    State(state): State<Arc<AppState>>,
    session: Session,
    Json(payload): Json<LoginRequest>,
) -> impl IntoResponse {
    let brute_key = format!("login-{}", payload.username);
    
    // Check brute force (max 5 attempts, 1s initial delay)
    let (allowed, delay_ms) = state.brute_force_service.check_and_register(&brute_key, 5, 1000).await;
    if !allowed {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "errors": [{
                    "message": format!("Too many login attempts. Please try again in {} seconds.", delay_ms / 1000),
                    "type": "TooManyRequestsError"
                }]
            }))
        ).into_response();
    }

    let user = sqlx::query_as!(
        User,
        r#"
        SELECT id, name, slug, password, email, profile_image, cover_image, bio, website, location, facebook, twitter, meta_title, meta_description, status, last_seen,
               accessibility, tour, comment_notifications, free_member_signup_notification, paid_subscription_started_notification, paid_subscription_canceled_notification,
               mention_notifications, recommendation_notifications, milestone_notifications, donation_notifications, created_at, updated_at
        FROM users
        WHERE email = ?
        LIMIT 1
        "#,
        payload.username
    )
    .fetch_optional(&state.db)
    .await;

    match user {
        Ok(Some(u)) => {
            let password_hash = u.password.as_deref().unwrap_or("");
            if u.status == "active" && verify(&payload.password, password_hash).unwrap_or(false) {
                // Success: reset brute force and cycle session ID to prevent session fixation
                state.brute_force_service.reset(&brute_key).await;
                let _ = session.cycle_id().await;

                if let Err(e) = session.insert("user_id", &u.id).await {
                    tracing::error!("Failed to insert user_id into session: {:?}", e);
                    return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response();
                }
                Json(json!({ "users": vec![u] })).into_response()
            } else {
                (StatusCode::UNAUTHORIZED, Json(json!({ "errors": [{"message": "Access Denied.", "type": "UnauthorizedError"}] }))).into_response()
            }
        }
        _ => (StatusCode::UNAUTHORIZED, Json(json!({ "errors": [{"message": "Access Denied.", "type": "UnauthorizedError"}] }))).into_response(),
    }
}

async fn logout(session: Session) -> impl IntoResponse {
    if let Err(e) = session.delete().await {
        tracing::error!("Failed to delete session: {:?}", e);
        return StatusCode::INTERNAL_SERVER_ERROR;
    }
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests {
    use super::*;
    use bcrypt::hash;

    #[test]
    fn test_password_hash_and_verify() {
        let password = "test_password_123";
        
        let hashed = hash(password, 10).expect("Failed to hash password");
        println!("Hashed password: {}", hashed);
        
        let is_valid = verify(password, &hashed).expect("Failed to verify password");
        assert!(is_valid, "Password verification should succeed");
        
        let is_invalid = verify("wrong_password", &hashed).expect("Failed to verify password");
        assert!(!is_invalid, "Wrong password should fail verification");
    }
}

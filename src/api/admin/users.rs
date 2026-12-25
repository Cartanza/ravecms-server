//! Admin API: Users (staff) management.
//! 
//! CRUD operations for staff users/admins.
//! 
//! # Endpoints
//! - `GET /users` - List staff users
//! - `GET /users/{id}` - Get user
//! - `PUT /users/{id}` - Update user

use axum::{
    routing::{get, put},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path, Query},
    Extension,
    http::StatusCode,
};
use serde::{Deserialize};
use serde_json::{json};
use bcrypt::{verify, hash, DEFAULT_COST};
use chrono::Utc;
use crate::models::{AppState, User, Role, ActionEvent};
use crate::services::action_helpers;
use crate::api::admin::middleware::AdminAuthContext;
use std::sync::Arc;
use tower_sessions::Session;
use crate::api::common::GhostParams;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/users", get(browse_users))
        .route("/users/me/", get(read_user_me))
        .route("/users/me", get(read_user_me))
        .route("/users/password/", put(change_password))
        .route("/users/password", put(change_password))
        .route("/users/{id}/", get(read_user))
        .route("/users/{id}", get(read_user))
        .route("/users/{id}/", put(edit_user))
        .route("/users/{id}", put(edit_user))
}

async fn get_user_roles(state: &Arc<AppState>, user_id: &str) -> Vec<Role> {
    let result = sqlx::query_as!(
        Role,
        r#"
        SELECT r.id, r.name, r.description, r.created_at, r.created_by, r.updated_at, r.updated_by
        FROM roles r
        INNER JOIN roles_users ru ON r.id = ru.role_id
        WHERE ru.user_id = ?
        "#,
        user_id
    )
    .fetch_all(&state.db)
    .await;

    match result {
        Ok(roles) => roles,
        Err(_) => Vec::new(),
    }
}

fn build_user_response_with_roles(user: User, roles: Vec<Role>) -> serde_json::Value {
    let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:2368".to_string());
    let url = format!("{}/author/{}/", ghost_url.trim_end_matches('/'), user.slug);

    let user_json = json!({
        "id": user.id,
        "name": user.name,
        "slug": user.slug,
        "email": user.email,
        "profile_image": user.profile_image,
        "cover_image": user.cover_image,
        "bio": user.bio,
        "website": user.website,
        "location": user.location,
        "facebook": user.facebook,
        "twitter": user.twitter,
        "accessibility": user.accessibility,
        "status": user.status,
        "meta_title": user.meta_title,
        "meta_description": user.meta_description,
        "tour": user.tour,
        "last_seen": user.last_seen,
        "comment_notifications": user.comment_notifications.unwrap_or(1) != 0,
        "free_member_signup_notification": user.free_member_signup_notification.unwrap_or(1) != 0,
        "paid_subscription_started_notification": user.paid_subscription_started_notification.unwrap_or(1) != 0,
        "paid_subscription_canceled_notification": user.paid_subscription_canceled_notification.unwrap_or(0) != 0,
        "mention_notifications": user.mention_notifications.unwrap_or(1) != 0,
        "recommendation_notifications": user.recommendation_notifications.unwrap_or(1) != 0,
        "milestone_notifications": user.milestone_notifications.unwrap_or(1) != 0,
        "donation_notifications": user.donation_notifications.unwrap_or(1) != 0,
        "created_at": user.created_at,
        "updated_at": user.updated_at,
        "url": url,
        "roles": roles,
    });

    user_json
}

async fn read_user_me(
    State(state): State<Arc<AppState>>,
    session: Session,
    Query(params): Query<GhostParams>,
) -> impl IntoResponse {
    let user_id = match session.get::<String>("user_id").await {
        Ok(Some(uid)) => uid,
        _ => return (axum::http::StatusCode::UNAUTHORIZED, Json(json!({ "errors": [{"message": "Not authenticated"}] }))).into_response(),
    };

    let include_roles = params.includes("roles");

    let user = sqlx::query_as!(
        User,
        r#"
        SELECT id, name, slug, password, email, profile_image, cover_image, bio, website, location, facebook, twitter, meta_title, meta_description, status, last_seen,
               accessibility, tour, comment_notifications, free_member_signup_notification, paid_subscription_started_notification, paid_subscription_canceled_notification,
               mention_notifications, recommendation_notifications, milestone_notifications, donation_notifications, created_at, updated_at
        FROM users
        WHERE id = ?
        "#,
        user_id
    )
    .fetch_optional(&state.db)
    .await;

    match user {
        Ok(Some(u)) => {
            let roles = if include_roles {
                get_user_roles(&state, &u.id).await
            } else {
                Vec::new()
            };
            let user_response = build_user_response_with_roles(u, roles);
            Json(json!({ "users": vec![user_response] })).into_response()
        }
        Ok(None) => (axum::http::StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "User not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch user: {:?}", e);
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn browse_users(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> impl IntoResponse {
    let limit = params.get_limit();
    let offset = params.get_offset();
    let include_roles = params.includes("roles");

    let users = sqlx::query_as!(
        User,
        r#"
        SELECT id, name, slug, password, email, profile_image, cover_image, bio, website, location, facebook, twitter, meta_title, meta_description, status, last_seen,
               accessibility, tour, comment_notifications, free_member_signup_notification, paid_subscription_started_notification, paid_subscription_canceled_notification,
               mention_notifications, recommendation_notifications, milestone_notifications, donation_notifications, created_at, updated_at
        FROM users
        ORDER BY name ASC
        LIMIT ? OFFSET ?
        "#,
        limit,
        offset
    )
    .fetch_all(&state.db)
    .await;

    match users {
        Ok(u) => {
            let mut users_response: Vec<serde_json::Value> = Vec::new();
            for user in u {
                let roles = if include_roles {
                    get_user_roles(&state, &user.id).await
                } else {
                    Vec::new()
                };
                users_response.push(build_user_response_with_roles(user, roles));
            }
            Json(json!({ "users": users_response })).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to fetch users: {:?}", e);
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn read_user(
    State(state): State<Arc<AppState>>,
    session: Session,
    Path(id): Path<String>,
    Query(params): Query<GhostParams>,
) -> impl IntoResponse {
    let target_id = if id == "me" {
        match session.get::<String>("user_id").await {
            Ok(Some(uid)) => uid,
            _ => return (axum::http::StatusCode::UNAUTHORIZED, Json(json!({ "errors": [{"message": "Not authenticated"}] }))).into_response(),
        }
    } else {
        id
    };

    let include_roles = params.includes("roles");

    let user = sqlx::query_as!(
        User,
        r#"
        SELECT id, name, slug, password, email, profile_image, cover_image, bio, website, location, facebook, twitter, meta_title, meta_description, status, last_seen,
               accessibility, tour, comment_notifications, free_member_signup_notification, paid_subscription_started_notification, paid_subscription_canceled_notification,
               mention_notifications, recommendation_notifications, milestone_notifications, donation_notifications, created_at, updated_at
        FROM users
        WHERE id = ? OR slug = ?
        LIMIT 1
        "#,
        target_id,
        target_id
    )
    .fetch_optional(&state.db)
    .await;

    match user {
        Ok(Some(u)) => {
            let roles = if include_roles {
                get_user_roles(&state, &u.id).await
            } else {
                Vec::new()
            };
            let user_response = build_user_response_with_roles(u, roles);
            Json(json!({ "users": vec![user_response] })).into_response()
        }
        Ok(None) => (axum::http::StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "User not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch user: {:?}", e);
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

#[derive(Deserialize)]
struct UserUpdatePayload {
    users: Vec<User>,
}

async fn edit_user(
    State(state): State<Arc<AppState>>,
    session: Session,
    Extension(auth): Extension<AdminAuthContext>,
    Path(id): Path<String>,
    Query(params): Query<GhostParams>,
    Json(payload): Json<UserUpdatePayload>,
) -> impl IntoResponse {
    let target_id = if id == "me" {
        match session.get::<String>("user_id").await {
            Ok(Some(uid)) => uid,
            _ => return (axum::http::StatusCode::UNAUTHORIZED, Json(json!({ "errors": [{"message": "Not authenticated"}] }))).into_response(),
        }
    } else {
        id
    };

    if payload.users.is_empty() {
        return (axum::http::StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No user data provided"}] }))).into_response();
    }

    let user_data = &payload.users[0];

    let comment_notifications = if user_data.comment_notifications.unwrap_or(1) != 0 { 1 } else { 0 };
    let free_member_signup_notification = if user_data.free_member_signup_notification.unwrap_or(1) != 0 { 1 } else { 0 };
    let paid_subscription_started_notification = if user_data.paid_subscription_started_notification.unwrap_or(1) != 0 { 1 } else { 0 };
    let paid_subscription_canceled_notification = if user_data.paid_subscription_canceled_notification.unwrap_or(0) != 0 { 1 } else { 0 };
    let mention_notifications = if user_data.mention_notifications.unwrap_or(1) != 0 { 1 } else { 0 };
    let recommendation_notifications = if user_data.recommendation_notifications.unwrap_or(1) != 0 { 1 } else { 0 };
    let milestone_notifications = if user_data.milestone_notifications.unwrap_or(1) != 0 { 1 } else { 0 };
    let donation_notifications = if user_data.donation_notifications.unwrap_or(1) != 0 { 1 } else { 0 };

    // Note: We don't update password here, that's changePassword endpoint
    let result = sqlx::query!(
        r#"
        UPDATE users
        SET name = ?, slug = ?, email = ?, profile_image = ?, cover_image = ?, bio = ?, website = ?, location = ?, facebook = ?, twitter = ?, meta_title = ?, meta_description = ?, status = ?,
            accessibility = ?, tour = ?, comment_notifications = ?, free_member_signup_notification = ?, paid_subscription_started_notification = ?, paid_subscription_canceled_notification = ?,
            mention_notifications = ?, recommendation_notifications = ?, milestone_notifications = ?, donation_notifications = ?
        WHERE id = ?
        "#,
        user_data.name,
        user_data.slug,
        user_data.email,
        user_data.profile_image,
        user_data.cover_image,
        user_data.bio,
        user_data.website,
        user_data.location,
        user_data.facebook,
        user_data.twitter,
        user_data.meta_title,
        user_data.meta_description,
        user_data.status,
        user_data.accessibility,
        user_data.tour,
        comment_notifications,
        free_member_signup_notification,
        paid_subscription_started_notification,
        paid_subscription_canceled_notification,
        mention_notifications,
        recommendation_notifications,
        milestone_notifications,
        donation_notifications,
        target_id
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            // Fetch updated user to return
            let updated_user = sqlx::query_as!(
                User,
                r#"
                SELECT id, name, slug, password, email, profile_image, cover_image, bio, website, location, facebook, twitter, meta_title, meta_description, status, last_seen,
                       accessibility, tour, comment_notifications, free_member_signup_notification, paid_subscription_started_notification, paid_subscription_canceled_notification,
                       mention_notifications, recommendation_notifications, milestone_notifications, donation_notifications, created_at, updated_at
                FROM users
                WHERE id = ?
                "#,
                target_id
            )
            .fetch_one(&state.db)
            .await;

            match updated_user {
                Ok(u) => {
                    let include_roles = params.includes("roles");
                    let roles = if include_roles {
                        get_user_roles(&state, &u.id).await
                    } else {
                        Vec::new()
                    };
                    // Record action
                    let (actor_id, actor_type) = auth.actor();
                    let _ = action_helpers::record_user_action(
                        &state.db,
                        &u.id,
                        &actor_id,
                        actor_type,
                        ActionEvent::Edited,
                        Some(&u.name),
                    ).await;

                    let user_response = build_user_response_with_roles(u, roles);
                    Json(json!({ "users": vec![user_response] })).into_response()
                }
                Err(e) => {
                    tracing::error!("Failed to fetch updated user: {:?}", e);
                    (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
                }
            }
        }
        Err(e) => {
            tracing::error!("Failed to update user: {:?}", e);
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

#[derive(Deserialize)]
struct PasswordChangePayload {
    password: Vec<PasswordChangeData>,
}

#[derive(Deserialize)]
struct PasswordChangeData {
    #[serde(rename = "user_id")]
    user_id: String,
    #[serde(rename = "oldPassword")]
    old_password: String,
    #[serde(rename = "newPassword")]
    new_password: String,
    #[serde(rename = "ne2Password")]
    ne2_password: String,
}

async fn change_password(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
    Json(payload): Json<PasswordChangePayload>,
) -> impl IntoResponse {
    if payload.password.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let data = &payload.password[0];
    let (actor_id, actor_type) = auth.actor();

    // Enforce changing own password only (prevent horizontal/vertical password brute-force)
    if data.user_id != actor_id {
        tracing::warn!("User {} tried to change password for {}", actor_id, data.user_id);
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "errors": [{"message": "You can only change your own password"}] })),
        )
            .into_response();
    }

    // 1. Fetch user to verify old password
    let user = sqlx::query_as::<_, User>(
        r#"
        SELECT id, name, slug, password, email, profile_image, cover_image, bio, website, location, facebook, twitter, meta_title, meta_description, status, last_seen,
               accessibility, tour, comment_notifications, free_member_signup_notification, paid_subscription_started_notification, paid_subscription_canceled_notification,
               mention_notifications, recommendation_notifications, milestone_notifications, donation_notifications, created_at, updated_at
        FROM users
        WHERE id = ?
        "#
    )
    .bind(&data.user_id)
    .fetch_optional(&state.db)
    .await;

    let user = match user {
        Ok(Some(u)) => u,
        Ok(None) => return (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "User not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch user for password change: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response();
        }
    };

    // 2. Verify old password
    let current_hash = user.password.as_deref().unwrap_or("");
    if !verify(&data.old_password, current_hash).unwrap_or(false) {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "errors": [{"message": "Your current password is incorrect"}] }))).into_response();
    }

    // 3. Validate new password
    if data.new_password.len() < 10 {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "errors": [{"message": "Password must be at least 10 characters long."}] }))).into_response();
    }
    if data.new_password != data.ne2_password {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "errors": [{"message": "Passwords do not match."}] }))).into_response();
    }

    // 4. Hash and Update
    let new_hash = match hash(&data.new_password, DEFAULT_COST) {
        Ok(h) => h,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal error"}] }))).into_response(),
    };

    let now = Utc::now().naive_utc();
    let result = sqlx::query!("UPDATE users SET password = ?, updated_at = ? WHERE id = ?", new_hash, now, user.id)
        .execute(&state.db)
        .await;

    match result {
        Ok(_) => {
            // Record action
            let _ = action_helpers::record_user_action(
                &state.db,
                &user.id,
                &actor_id,
                actor_type,
                ActionEvent::Edited,
                Some("password"),
            ).await;

            Json(json!({ "password": [{ "message": "Password changed successfully" }] })).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to update password: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

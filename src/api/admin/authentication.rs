//! Admin API: Authentication endpoints.
//! 
//! Handles user authentication flows for Ghost admin:
//! - Password reset: Generate reset token and reset password
//! - Setup: Initial admin account setup (first-time setup)
//! - Invitation: Accept staff invitation
//! 
//! # Endpoints
//! - `POST /authentication/password_reset` - Generate password reset token
//! - `PUT /authentication/password_reset` - Reset password with token
//! - `POST /authentication/setup` - Initial admin setup
//! - `GET /authentication/setup` - Check if setup is complete
//! - `GET /authentication/invitation` - Check pending invitation
//! - `POST /authentication/invitation` - Accept invitation

use axum::{
    routing::{post, put, get},
    Router,
    response::{Json, IntoResponse},
    extract::{Query, State},
};
use serde_json::{json};
use crate::models::AppState;
use std::sync::Arc;
use serde::Deserialize;
use chrono::Utc;
use axum::http::StatusCode;
use bcrypt::{hash, DEFAULT_COST};
use tower_sessions::Session;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use base64::Engine;
use crate::render_template;

type HmacSha256 = Hmac<Sha256>;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/authentication/password_reset", post(api_generate_reset_token))
        .route("/authentication/password_reset", put(api_reset_password))
        .route("/authentication/setup", post(setup))
        .route("/authentication/setup", get(is_setup))
        .route("/authentication/invitation", get(is_invitation))
        .route("/authentication/invitation", post(accept_invitation))
}

// ── Token helpers (shared logic) ─────────────────────────────────────

fn make_reset_token(email: &str, name: &str, password_hash: &str, db_hash: &str) -> String {
    let expires = Utc::now().timestamp_millis() + 86_400_000; // 24 hours
    let payload = format!("{}|{}", email, expires);
    let key = format!("{}{}", db_hash, password_hash);
    let mut mac = HmacSha256::new_from_slice(key.as_bytes()).expect("HMAC key");
    mac.update(payload.as_bytes());
    let hmac_hex = data_encoding::HEXLOWER.encode(&mac.finalize().into_bytes());
    let token_str = format!("{}|{}|{}|{}", email, expires, name, hmac_hex);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(token_str.as_bytes())
}

fn parse_token(token: &str) -> Option<(String, i64, String, String)> {
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(token).ok()?;
    let s = String::from_utf8(bytes).ok()?;
    let parts: Vec<&str> = s.splitn(4, '|').collect();
    if parts.len() != 4 { return None; }
    Some((parts[0].to_string(), parts[1].parse().ok()?, parts[2].to_string(), parts[3].to_string()))
}

fn verify_token_hmac(email: &str, expires: i64, hmac_hex: &str, password_hash: &str, db_hash: &str) -> bool {
    let payload = format!("{}|{}", email, expires);
    let key = format!("{}{}", db_hash, password_hash);
    let mut mac = HmacSha256::new_from_slice(key.as_bytes()).expect("HMAC key");
    mac.update(payload.as_bytes());
    data_encoding::HEXLOWER.encode(&mac.finalize().into_bytes()) == hmac_hex
}

// ── POST /authentication/password_reset  (request reset email) ───────

#[derive(Deserialize)]
struct PasswordResetRequest {
    password_reset: Vec<PasswordResetEmail>,
}

#[derive(Deserialize)]
struct PasswordResetEmail {
    email: String,
}

async fn api_generate_reset_token(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<PasswordResetRequest>,
) -> impl IntoResponse {
    if payload.password_reset.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No email provided"}] }))).into_response();
    }

    let email = payload.password_reset[0].email.trim().to_lowercase();

    // Look up user (silent failure for security)
    let user = sqlx::query_as::<_, crate::models::User>(
        "SELECT * FROM users WHERE email = ? LIMIT 1"
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await;

    if let Ok(Some(user)) = user {
        let password_hash = user.password.as_deref().unwrap_or("");
        let db_hash = state.settings.get_string("db_hash").await.unwrap_or(None).unwrap_or_default();
        let token = make_reset_token(&email, &user.name, password_hash, &db_hash);

        let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
        let reset_url = format!("{}/ghost/reset/{}", ghost_url, token);
        let site_title = state.settings.get_string("title").await.unwrap_or(None).unwrap_or_else(|| "Ghost".to_string());

        let email_data = json!({
            "user": { "name": user.name },
            "resetUrl": reset_url,
            "siteTitle": site_title,
            "siteUrl": ghost_url,
            "recipientEmail": email,
        });

        let email_html = render_template(&state, "emails/reset-password", email_data, None, None, None).await;

        match state.mailer.send_email(&email, "Reset Password", &email_html).await {
            Ok(_) => println!("Password reset email sent to {}", email),
            Err(e) => eprintln!("Failed to send password reset email to {}: {}", email, e),
        }
    }

    // Always return success (security: don't reveal whether the email exists)
    Json(json!({ "password_reset": [{ "message": "Check your email for further instructions." }] })).into_response()
}

// ── PUT /authentication/password_reset  (complete reset) ─────────────

#[derive(Deserialize)]
struct PasswordResetComplete {
    password_reset: Vec<PasswordResetData>,
}

#[derive(Deserialize)]
struct PasswordResetData {
    token: String,
    #[serde(rename = "newPassword")]
    new_password: String,
    #[serde(rename = "ne2Password")]
    ne2_password: String,
}

async fn api_reset_password(
    State(state): State<Arc<AppState>>,
    session: Session,
    Json(payload): Json<PasswordResetComplete>,
) -> impl IntoResponse {
    if payload.password_reset.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let data = &payload.password_reset[0];

    // Decode the token (may be URL-encoded from frontend)
    let raw_token = urlencoding::decode(&data.token).unwrap_or_else(|_| data.token.clone().into()).to_string();

    let (email, expires, _name, hmac_hex) = match parse_token(&raw_token) {
        Some(parts) => parts,
        None => return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Cannot reset password.", "context": "Invalid password reset link."}] }))).into_response(),
    };

    // Check expiry
    if Utc::now().timestamp_millis() > expires {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Cannot reset password.", "context": "Password reset link expired."}] }))).into_response();
    }

    // Validate passwords
    if data.new_password.len() < 10 {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "errors": [{"message": "Password must be at least 10 characters long."}] }))).into_response();
    }
    if data.new_password != data.ne2_password {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "errors": [{"message": "Passwords do not match."}] }))).into_response();
    }

    // Look up user
    let user = match sqlx::query_as::<_, crate::models::User>("SELECT * FROM users WHERE email = ? LIMIT 1")
        .bind(&email)
        .fetch_optional(&state.db)
        .await {
        Ok(Some(u)) => u,
        _ => return (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "User not found."}] }))).into_response(),
    };

    // Verify HMAC
    let password_hash = user.password.as_deref().unwrap_or("");
    let db_hash = state.settings.get_string("db_hash").await.unwrap_or(None).unwrap_or_default();

    if !verify_token_hmac(&email, expires, &hmac_hex, password_hash, &db_hash) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Cannot reset password.", "context": "Password reset link has already been used."}] }))).into_response();
    }

    // Hash new password and update
    let new_hash = match hash(&data.new_password, DEFAULT_COST) {
        Ok(h) => h,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal error"}] }))).into_response(),
    };

    let now = Utc::now().naive_utc();
    if let Err(e) = sqlx::query!("UPDATE users SET password = ?, status = 'active', updated_at = ? WHERE id = ?", new_hash, now, user.id)
        .execute(&state.db)
        .await {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Failed to update password: {}", e)}] }))).into_response();
    }

    // Auto-login
    let _ = session.insert("user_id", &user.id).await;

    Json(json!({ "password_reset": [{ "message": "Password updated successfully." }] })).into_response()
}

#[derive(Deserialize)]
struct SetupInput {
    name: String,
    email: String,
    password: String,
    blog_title: String,
}

#[derive(Deserialize)]
struct SetupPayload {
    setup: Vec<SetupInput>,
}

async fn setup(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SetupPayload>,
) -> impl IntoResponse {
    // Reject setup if any user already exists
    let existing_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
        .fetch_one(&state.db)
        .await
        .unwrap_or((1,));
    if existing_count.0 > 0 {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "errors": [{"message": "Setup has already been completed"}] })),
        )
            .into_response();
    }

    if payload.setup.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.setup[0];
    let user_id = crate::models::generate_object_id();
    let now = Utc::now().naive_utc();
    let hashed_password = match hash(&input.password, DEFAULT_COST) {
        Ok(h) => h,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to hash password"}] }))).into_response(),
    };
    let slug = input.name.to_lowercase().replace(" ", "-");

    let mut tx = match state.db.begin().await {
        Ok(t) => t,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Transaction error: {}", e)}] }))).into_response(),
    };

    // Create user
    let _ = sqlx::query!(
        "INSERT INTO users (id, name, slug, password, email, created_at, created_by) VALUES (?, ?, ?, ?, ?, ?, ?)",
        user_id, input.name, slug, hashed_password, input.email, now, user_id
    )
    .execute(&mut *tx)
    .await;

    // Update blog title
    let _ = sqlx::query!(
        "UPDATE settings SET value = ?, updated_at = ?, updated_by = ? WHERE `key` = 'title'",
        input.blog_title, now, user_id
    )
    .execute(&mut *tx)
    .await;

    if let Err(e) = tx.commit().await {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Commit error: {}", e)}] }))).into_response();
    }

    let user = sqlx::query_as::<_, crate::models::User>("SELECT * FROM users WHERE id = ?")
        .bind(&user_id)
        .fetch_one(&state.db)
        .await;

    match user {
        Ok(u) => (StatusCode::CREATED, Json(json!({ "users": [u] }))).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch created user"}] }))).into_response(),
    }
}

async fn is_setup(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
        .fetch_one(&state.db)
        .await
        .unwrap_or((0,));

    Json(json!({ "setup": count.0 > 0 }))
}

#[derive(Deserialize)]
struct InvitationQuery {
    email: String,
}

/// GET /authentication/invitation?email=... - Check if a valid invitation exists for this email
async fn is_invitation(
    State(state): State<Arc<AppState>>,
    Query(query): Query<InvitationQuery>,
) -> impl IntoResponse {
    let email = query.email.trim().to_lowercase();
    let now_ms = Utc::now().timestamp_millis();

    let invite = sqlx::query!(
        "SELECT id, expires FROM invites WHERE email = ? AND status = 'sent'",
        email
    )
    .fetch_optional(&state.db)
    .await;

    match invite {
        Ok(Some(inv)) => {
            let valid = inv.expires > now_ms;
            Json(json!({ "invitation": [{ "valid": valid }] })).into_response()
        }
        _ => {
            Json(json!({ "invitation": [{ "valid": false }] })).into_response()
        }
    }
}

#[derive(Deserialize)]
struct AcceptInvitationPayload {
    invitation: Vec<AcceptInvitationData>,
}

#[derive(Deserialize)]
struct AcceptInvitationData {
    name: String,
    email: String,
    password: String,
    token: String,
}

/// POST /authentication/invitation - Accept an invitation (JSON API)
async fn accept_invitation(
    State(state): State<Arc<AppState>>,
    session: Session,
    Json(payload): Json<AcceptInvitationPayload>,
) -> impl IntoResponse {
    if payload.invitation.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No invitation data provided"}] }))).into_response();
    }

    let data = &payload.invitation[0];
    let email = data.email.trim().to_lowercase();
    let name = data.name.trim().to_string();
    let password = &data.password;

    // Validate password
    if password.len() < 10 {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "errors": [{"message": "Password must be at least 10 characters long."}] }))).into_response();
    }

    // Decode the invite token
    let decoded_url = match urlencoding::decode(&data.token) {
        Ok(d) => d.to_string(),
        Err(_) => return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Invalid token"}] }))).into_response(),
    };
    let token_bytes = match base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        &decoded_url,
    ) {
        Ok(b) => b,
        Err(_) => return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Invalid token encoding"}] }))).into_response(),
    };
    let _token_str = match String::from_utf8(token_bytes) {
        Ok(s) => s,
        Err(_) => return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Invalid token format"}] }))).into_response(),
    };

    // Check if user already exists
    let existing = sqlx::query!("SELECT id FROM users WHERE email = ?", email)
        .fetch_optional(&state.db)
        .await;

    if let Ok(Some(_)) = existing {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "errors": [{"message": "A user with this email address already exists."}] }))).into_response();
    }

    // Look up the invite
    let invite = sqlx::query_as!(
        crate::models::Invite,
        r#"SELECT i.id, i.role_id, i.status, i.token, i.email, i.expires, i.created_at, i.created_by, i.updated_at, i.updated_by, r.name as role_name
           FROM invites i
           LEFT JOIN roles r ON i.role_id = r.id
           WHERE i.email = ? AND i.status = 'sent'"#,
        email
    )
    .fetch_optional(&state.db)
    .await;

    let invite = match invite {
        Ok(Some(inv)) => inv,
        _ => return (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Invitation not found."}] }))).into_response(),
    };

    // Constant-time verification of the submitted invite token against the stored token
    let token_matches = {
        let ct_eq = |a: &[u8], b: &[u8]| -> bool {
            if a.len() != b.len() {
                return false;
            }
            let mut diff = 0u8;
            for (x, y) in a.iter().zip(b.iter()) {
                diff |= x ^ y;
            }
            diff == 0
        };
        ct_eq(invite.token.as_bytes(), data.token.as_bytes())
            || ct_eq(invite.token.as_bytes(), decoded_url.as_bytes())
    };
    if !token_matches {
        return (StatusCode::FORBIDDEN, Json(json!({ "errors": [{"message": "Invalid invitation token."}] }))).into_response();
    }

    // Check expiry
    let now_ms = Utc::now().timestamp_millis();
    if invite.expires < now_ms {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "errors": [{"message": "Invitation has expired."}] }))).into_response();
    }

    // Hash password
    let hashed_password = match hash(password, DEFAULT_COST) {
        Ok(h) => h,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal error"}] }))).into_response(),
    };

    let user_id = crate::models::generate_object_id();
    let now = Utc::now().naive_utc();
    let slug = name.to_lowercase().replace(' ', "-");

    let mut tx = match state.db.begin().await {
        Ok(t) => t,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal error"}] }))).into_response(),
    };

    // Create user
    let _ = sqlx::query!(
        "INSERT INTO users (id, name, slug, password, email, status, created_at, created_by) VALUES (?, ?, ?, ?, ?, 'active', ?, ?)",
        user_id, name, slug, hashed_password, email, now, user_id
    )
    .execute(&mut *tx)
    .await;

    // Assign role
    let role_user_id = crate::models::generate_object_id();
    let _ = sqlx::query!(
        "INSERT INTO roles_users (id, role_id, user_id) VALUES (?, ?, ?)",
        role_user_id, invite.role_id, user_id
    )
    .execute(&mut *tx)
    .await;

    // Delete the invite
    let _ = sqlx::query!("DELETE FROM invites WHERE id = ?", invite.id)
        .execute(&mut *tx)
        .await;

    if let Err(e) = tx.commit().await {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Commit error: {}", e)}] }))).into_response();
    }

    // Auto-login
    let _ = session.insert("user_id", &user_id).await;

    // Return the user
    let user = sqlx::query_as::<_, crate::models::User>("SELECT * FROM users WHERE id = ?")
        .bind(&user_id)
        .fetch_one(&state.db)
        .await;

    match user {
        Ok(u) => (StatusCode::CREATED, Json(json!({ "users": [u] }))).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch created user"}] }))).into_response(),
    }
}


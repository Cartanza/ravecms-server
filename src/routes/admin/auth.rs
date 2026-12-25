//! Admin auth route - Admin login page.
//! 
//! Handles admin user authentication (login/logout).

use crate::models::*;
use crate::render_template;
use axum::{
    extract::{State, Form, Path},
    response::{Html, IntoResponse, Redirect},
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use tower_sessions::Session;
use bcrypt::{verify, hash, DEFAULT_COST};
use base64::Engine;
use chrono::Utc;
use hmac::{Hmac, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

#[derive(Deserialize)]
pub struct SigninForm {
    pub identification: String,
    pub password: String,
}

pub async fn get_signin(
    State(state): State<Arc<AppState>>,
    session: Session,
) -> impl IntoResponse {
    if let Ok(Some(_)) = session.get::<String>("user_id").await {
        return Redirect::to("/ghost").into_response();
    }

    // Detection for first-time owner setup (user exists with id=1 but no password)
    let user_opt = sqlx::query_as::<_, User>("SELECT * FROM users LIMIT 1")
        .fetch_optional(&state.db)
        .await
        .unwrap_or(None);

    if let Some(user) = user_opt {
        if user.id == "1" && user.password.as_deref().unwrap_or("").is_empty() {
             let db_hash = state.settings.get_string("db_hash").await.unwrap_or(None).unwrap_or_default();
             let token = generate_reset_token(&user.email, &user.name, "", &db_hash);
             return Redirect::to(&format!("/ghost/reset/{}", token)).into_response();
        }
    }

    let data = json!({});
    let rendered = super::render_admin(&state, "admin/templates/signin_index", data, &session, None).await;
    Html(rendered).into_response()
}

pub async fn post_signin(
    State(state): State<Arc<AppState>>,
    session: Session,
    Form(form): Form<SigninForm>,
) -> impl IntoResponse {
    // 1. Brute Force Protection
    let (allowed, delay_ms) = state.brute_force_service.check_and_register(&form.identification, 5, 1000).await;
    if !allowed {
        let data = json!({
            "error": format!("Too many attempts. Please try again in {} seconds.", delay_ms / 1000),
            "identification": form.identification
        });
        let rendered = super::render_admin(&state, "admin/templates/signin_index", data, &session, None).await;
        return Html(rendered).into_response();
    }

    // 2. Fetch user by email or slug (identification)
    let user_result = sqlx::query_as::<_, User>(
        "SELECT * FROM users WHERE email = ? OR slug = ? LIMIT 1"
    )
    .bind(&form.identification)
    .bind(&form.identification)
    .fetch_optional(&state.db)
    .await;

    match user_result {
        Ok(Some(user)) => {
            // 3. Verify active status & password
            let password_hash = user.password.as_deref().unwrap_or("");
            if user.status == "active" && verify(&form.password, password_hash).unwrap_or(false) {
                // 4. Success -> Reset brute-force counter, regenerate session and set user_id
                state.brute_force_service.reset(&form.identification).await;
                let _ = session.cycle_id().await;
                session.insert("user_id", user.id).await.unwrap();
                Redirect::to("/ghost").into_response()
            } else {
                // 5. Generic error message (prevent enumeration)
                let data = json!({
                    "error": "Invalid email or password",
                    "identification": form.identification
                });
                let rendered = super::render_admin(&state, "admin/templates/signin_index", data, &session, None).await;
                Html(rendered).into_response()
            }
        }
        _ => {
            // 6. Generic error message (prevent enumeration)
            let data = json!({
                "error": "Invalid email or password",
                "identification": form.identification
            });
            let rendered = super::render_admin(&state, "admin/templates/signin_index", data, &session, None).await;
            Html(rendered).into_response()
        }
    }
}

pub async fn signout(session: Session) -> impl IntoResponse {
    session.clear().await;
    Redirect::to("/ghost/signin")
}

// ── Forgot Password ──────────────────────────────────────────────────

pub async fn get_forgot(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let data = json!({});
    let rendered = render_template(&state, "admin/templates/email/forgot_index", data, None, None, None).await;
    Html(rendered).into_response()
}

#[derive(Deserialize)]
pub struct ForgotForm {
    pub email: String,
}

fn generate_reset_token(email: &str, name: &str, password_hash: &str, db_hash: &str) -> String {
    let expires = Utc::now().timestamp_millis() + 86_400_000; // 24 hours
    let payload = format!("{}|{}", email, expires);
    let key = format!("{}{}", db_hash, password_hash);
    let mut mac = HmacSha256::new_from_slice(key.as_bytes())
        .expect("HMAC can take key of any size");
    mac.update(payload.as_bytes());
    let hmac_result = data_encoding::HEXLOWER.encode(&mac.finalize().into_bytes());
    let token_str = format!("{}|{}|{}|{}", email, expires, name, hmac_result);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(token_str.as_bytes())
}

fn parse_reset_token(token: &str) -> Option<(String, i64, String, String)> {
    let decoded_bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(token).ok()?;
    let decoded = String::from_utf8(decoded_bytes).ok()?;
    let parts: Vec<&str> = decoded.splitn(4, '|').collect();
    if parts.len() != 4 {
        return None;
    }
    let email = parts[0].to_string();
    let expires: i64 = parts[1].parse().ok()?;
    let name = parts[2].to_string();
    let hmac_hex = parts[3].to_string();
    Some((email, expires, name, hmac_hex))
}

fn verify_reset_token(email: &str, expires: i64, hmac_hex: &str, password_hash: &str, db_hash: &str) -> bool {
    let payload = format!("{}|{}", email, expires);
    let key = format!("{}{}", db_hash, password_hash);
    let mut mac = HmacSha256::new_from_slice(key.as_bytes())
        .expect("HMAC can take key of any size");
    mac.update(payload.as_bytes());
    let expected = data_encoding::HEXLOWER.encode(&mac.finalize().into_bytes());
    expected == hmac_hex
}

pub async fn post_forgot(
    State(state): State<Arc<AppState>>,
    Form(form): Form<ForgotForm>,
) -> impl IntoResponse {
    let email = form.email.trim().to_lowercase();
    let success_data = json!({
        "success": "If the email address exists, a password reset link has been sent.",
        "email": email
    });

    let user = sqlx::query_as::<_, User>(
        "SELECT * FROM users WHERE email = ? LIMIT 1"
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await;

    if let Ok(Some(user)) = user {
        let password_hash = user.password.as_deref().unwrap_or("");
        let db_hash = state.settings.get_string("db_hash").await.unwrap_or(None).unwrap_or_default();
        let token = generate_reset_token(&email, &user.name, password_hash, &db_hash);

        let ghost_url = std::env::var("GHOST_URL")
            .unwrap_or_else(|_| "http://localhost:3000".to_string());
        let reset_url = format!("{}/ghost/reset/{}", ghost_url, token);

        let site_title = state.settings.get_string("title").await.unwrap_or(None).unwrap_or_else(|| "Ghost".to_string());
        let site_url = ghost_url.clone();

        let email_data = json!({
            "user": { "name": user.name },
            "resetUrl": reset_url,
            "siteTitle": site_title,
            "siteUrl": site_url,
            "recipientEmail": email,
        });

        let email_html = render_template(&state, "emails/reset-password", email_data, None, None, None).await;

        match state.mailer.send_email(&email, "Reset Password", &email_html).await {
            Ok(_) => tracing::info!("Password reset email sent (email hidden in logs)"),
            Err(e) => tracing::error!("Failed to send password reset email: {}", e),
        }
    }

    let rendered = render_template(&state, "admin/templates/email/forgot_index", success_data, None, None, None).await;
    Html(rendered).into_response()
}

// ── Reset Password ───────────────────────────────────────────────────

pub async fn get_reset(
    State(state): State<Arc<AppState>>,
    Path(token): Path<String>,
) -> impl IntoResponse {
    match parse_reset_token(&token) {
        Some((email, expires, name, _)) => {
            let now = Utc::now().timestamp_millis();
            if now > expires {
                let data = json!({
                    "error": "Cannot reset password. Link expired. Request a new one from the login page."
                });
                let rendered = render_template(&state, "admin/templates/email/forgot_index", data, None, None, None).await;
                return Html(rendered).into_response();
            }

            // Check if it's the first setup flow (user exists but has no password)
            let is_setup = match sqlx::query_scalar::<_, String>("SELECT password FROM users WHERE email = ? LIMIT 1")
                .bind(&email)
                .fetch_optional(&state.db)
                .await {
                Ok(Some(p)) => p.is_empty(),
                _ => false,
            };

            let data = json!({ 
                "token": token,
                "isSetup": is_setup,
                "name": name
            });
            let rendered = render_template(&state, "admin/templates/email/reset_index", data, None, None, None).await;
            Html(rendered).into_response()
        }
        None => {
            let data = json!({
                "error": "Cannot reset password. Invalid link."
            });
            let rendered = render_template(&state, "admin/templates/email/forgot_index", data, None, None, None).await;
            Html(rendered).into_response()
        }
    }
}

#[derive(Deserialize)]
pub struct ResetForm {
    #[serde(rename = "newPassword")]
    pub new_password: String,
    #[serde(rename = "ne2Password")]
    pub ne2_password: String,
}

pub async fn post_reset(
    State(state): State<Arc<AppState>>,
    session: Session,
    Path(token): Path<String>,
    Form(form): Form<ResetForm>,
) -> impl IntoResponse {
    let (email, expires, _name, hmac_hex) = match parse_reset_token(&token) {
        Some(parts) => parts,
        None => {
            let data = json!({ "error": "Cannot reset password. Invalid link.", "token": token });
            let rendered = render_template(&state, "admin/templates/email/reset_index", data, None, None, None).await;
            return Html(rendered).into_response();
        }
    };

    let now = Utc::now().timestamp_millis();
    if now > expires {
        let data = json!({ "error": "Cannot reset password. Link expired." });
        let rendered = render_template(&state, "admin/templates/email/forgot_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    if form.new_password.len() < 10 {
        let data = json!({ "error": "Password must be at least 10 characters long.", "token": token });
        let rendered = render_template(&state, "admin/templates/email/reset_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    if form.new_password != form.ne2_password {
        let data = json!({ "error": "Passwords do not match.", "token": token });
        let rendered = render_template(&state, "admin/templates/email/reset_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    let user = match sqlx::query_as::<_, User>("SELECT * FROM users WHERE email = ? LIMIT 1")
        .bind(&email)
        .fetch_optional(&state.db)
        .await {
        Ok(Some(u)) => u,
        _ => {
            let data = json!({ "error": "Cannot reset password.", "token": token });
            let rendered = render_template(&state, "admin/templates/email/reset_index", data, None, None, None).await;
            return Html(rendered).into_response();
        }
    };

    let password_hash = user.password.as_deref().unwrap_or("");
    let db_hash = state.settings.get_string("db_hash").await.unwrap_or(None).unwrap_or_default();

    if !verify_reset_token(&email, expires, &hmac_hex, password_hash, &db_hash) {
        let data = json!({ "error": "Cannot reset password. Link already used." });
        let rendered = render_template(&state, "admin/templates/email/forgot_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    let new_hash = match hash(&form.new_password, DEFAULT_COST) {
        Ok(h) => h,
        Err(_) => {
            let data = json!({ "error": "Internal error.", "token": token });
            let rendered = render_template(&state, "admin/templates/email/reset_index", data, None, None, None).await;
            return Html(rendered).into_response();
        }
    };

    let now_dt = Utc::now().naive_utc();
    if let Err(_) = sqlx::query!("UPDATE users SET password = ?, status = 'active', updated_at = ? WHERE id = ?", new_hash, now_dt, user.id)
        .execute(&state.db)
        .await {
        let data = json!({ "error": "Failed to update password.", "token": token });
        let rendered = render_template(&state, "admin/templates/email/reset_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    session.insert("user_id", &user.id).await.unwrap();
    Redirect::to("/ghost").into_response()
}

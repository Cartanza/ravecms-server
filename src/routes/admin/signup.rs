//! Admin signup route - First-time admin setup.
//! 
//! Handles initial admin account creation during first-time setup.

use crate::models::*;
use crate::render_template;
use axum::{
    extract::{Query, State, Form},
    response::{Html, IntoResponse, Redirect},
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use tower_sessions::Session;
use bcrypt::{hash, DEFAULT_COST};
use chrono::Utc;

#[derive(Deserialize)]
pub struct SignupQuery {
    pub token: Option<String>,
}

#[derive(Deserialize)]
pub struct SignupForm {
    pub name: String,
    pub email: String,
    pub password: String,
    pub token: String,
}

/// Decode invite token: base64 -> "expires|email|uuid"
fn decode_invite_token(encoded_token: &str) -> Option<(i64, String, String)> {
    // URL-decode first, then base64-decode
    let decoded_url = urlencoding::decode(encoded_token).ok()?;
    let bytes = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        decoded_url.as_ref(),
    ).ok()?;
    let token_str = String::from_utf8(bytes).ok()?;
    let parts: Vec<&str> = token_str.splitn(3, '|').collect();
    if parts.len() == 3 {
        let expires = parts[0].parse::<i64>().ok()?;
        let email = parts[1].to_string();
        let uuid = parts[2].to_string();
        Some((expires, email, uuid))
    } else {
        None
    }
}

/// GET /ghost/signup/{token} - Show signup form
pub async fn get_signup(
    State(state): State<Arc<AppState>>,
    session: Session,
    Query(query): Query<SignupQuery>,
) -> impl IntoResponse {
    // If already logged in, redirect to dashboard
    if let Ok(Some(_)) = session.get::<String>("user_id").await {
        return Redirect::to("/ghost").into_response();
    }

    let token = match query.token {
        Some(t) if !t.is_empty() => t,
        _ => {
            let data = json!({ "error": "Invalid signup link. No invitation token provided." });
            let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
            return Html(rendered).into_response();
        }
    };

    // Decode and validate token
    let (expires, email, _uuid) = match decode_invite_token(&token) {
        Some(parts) => parts,
        None => {
            let data = json!({ "error": "Invalid signup link. The invitation token is malformed." });
            let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
            return Html(rendered).into_response();
        }
    };

    // Check if token is expired
    let now_ms = Utc::now().timestamp_millis();
    if expires < now_ms {
        let data = json!({ "error": "This invitation has expired. Please ask your administrator to send a new one." });
        let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    // Check if invite exists in database with matching email AND token
    let invite_token: Result<Option<String>, _> = sqlx::query_scalar(
        "SELECT token FROM invites WHERE email = ? AND status = 'sent'"
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await;

    let decoded_url_token = urlencoding::decode(&token)
        .map(|s| s.into_owned())
        .unwrap_or_else(|_| token.clone());

    let token_matches = match &invite_token {
        Ok(Some(stored_token)) => {
            constant_time_eq(stored_token.as_bytes(), token.as_bytes())
                || constant_time_eq(stored_token.as_bytes(), decoded_url_token.as_bytes())
        }
        _ => false,
    };

    if token_matches {
        // Valid invite found, show signup form
        let data = json!({
            "email": email,
            "token": token,
            "show_form": true
        });
        let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
        Html(rendered).into_response()
    } else {
        let data = json!({ "error": "This invitation is no longer valid. It may have already been used or revoked." });
        let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
        Html(rendered).into_response()
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// POST /ghost/signup - Process signup form
pub async fn post_signup(
    State(state): State<Arc<AppState>>,
    session: Session,
    Form(form): Form<SignupForm>,
) -> impl IntoResponse {
    // If already logged in, redirect
    if let Ok(Some(_)) = session.get::<String>("user_id").await {
        return Redirect::to("/ghost").into_response();
    }

    let email = form.email.trim().to_lowercase();
    let name = form.name.trim().to_string();
    let password = form.password.clone();
    let token = form.token.clone();

    // Validate password length (minimum 10 characters)
    if password.len() < 10 {
        let data = json!({
            "error": "Password must be at least 10 characters long.",
            "email": email,
            "name": name,
            "token": token,
            "show_form": true
        });
        let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    // Validate name is not empty
    if name.is_empty() {
        let data = json!({
            "error": "Please enter your name.",
            "email": email,
            "name": name,
            "token": token,
            "show_form": true
        });
        let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    // Decode token
    let (_expires, token_email, _uuid) = match decode_invite_token(&token) {
        Some(parts) => parts,
        None => {
            let data = json!({ "error": "Invalid invitation token." });
            let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
            return Html(rendered).into_response();
        }
    };

    // Ensure the email matches the token
    if token_email.to_lowercase() != email {
        let data = json!({
            "error": "Email address does not match the invitation.",
            "email": email,
            "name": name,
            "token": token,
            "show_form": true
        });
        let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    // Check if email already exists as a user
    let existing_user = sqlx::query!("SELECT id FROM users WHERE email = ?", email)
        .fetch_optional(&state.db)
        .await;

    if let Ok(Some(_)) = existing_user {
        let data = json!({
            "error": "A user with this email address already exists.",
            "email": email,
            "name": name,
            "token": token,
            "show_form": true
        });
        let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    // Look up the invite in the database
    let invite = sqlx::query_as!(
        Invite,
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
        _ => {
            let data = json!({ "error": "This invitation is no longer valid." });
            let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
            return Html(rendered).into_response();
        }
    };

    // Verify submitted token against the stored invite token in constant time
    let decoded_url_token = urlencoding::decode(&token)
        .map(|s| s.into_owned())
        .unwrap_or_else(|_| token.clone());
    if !constant_time_eq(invite.token.as_bytes(), token.as_bytes())
        && !constant_time_eq(invite.token.as_bytes(), decoded_url_token.as_bytes())
    {
        let data = json!({ "error": "This invitation is no longer valid." });
        let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    // Check invite expiry
    let now_ms = Utc::now().timestamp_millis();
    if invite.expires < now_ms {
        let data = json!({ "error": "This invitation has expired. Please ask your administrator to send a new one." });
        let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    // Hash the password
    let hashed_password = match hash(&password, DEFAULT_COST) {
        Ok(h) => h,
        Err(_) => {
            let data = json!({ "error": "An internal error occurred. Please try again." });
            let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
            return Html(rendered).into_response();
        }
    };

    let user_id = generate_object_id();
    let now = Utc::now().naive_utc();
    let slug = name.to_lowercase().replace(' ', "-");

    // Start transaction
    let mut tx = match state.db.begin().await {
        Ok(t) => t,
        Err(_) => {
            let data = json!({ "error": "An internal error occurred. Please try again." });
            let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
            return Html(rendered).into_response();
        }
    };

    // Create the user
    let create_result = sqlx::query!(
        "INSERT INTO users (id, name, slug, password, email, status, created_at, created_by) VALUES (?, ?, ?, ?, ?, 'active', ?, ?)",
        user_id, name, slug, hashed_password, email, now, user_id
    )
    .execute(&mut *tx)
    .await;

    if let Err(e) = create_result {
        tracing::error!("Failed to create user: {:?}", e);
        let data = json!({ "error": "Failed to create account. Please try again." });
        let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    // Assign role (insert into roles_users table)
    let role_result = sqlx::query!(
        "INSERT INTO roles_users (id, role_id, user_id) VALUES (?, ?, ?)",
        generate_object_id(), invite.role_id, user_id
    )
    .execute(&mut *tx)
    .await;

    if let Err(e) = role_result {
        tracing::error!("Failed to assign role: {:?}", e);
        // Non-fatal, continue
    }

    // Delete/invalidate the invite
    let _ = sqlx::query!("DELETE FROM invites WHERE id = ?", invite.id)
        .execute(&mut *tx)
        .await;

    // Commit transaction
    if let Err(e) = tx.commit().await {
        tracing::error!("Failed to commit signup transaction: {:?}", e);
        let data = json!({ "error": "An internal error occurred. Please try again." });
        let rendered = render_template(&state, "admin/templates/signup_index", data, None, None, None).await;
        return Html(rendered).into_response();
    }

    // Set session (auto-login)
    if let Err(e) = session.insert("user_id", &user_id).await {
        tracing::error!("Failed to set session after signup: {:?}", e);
    }

    // Send welcome email to the new user (fire-and-forget)
    {
        let state_clone = state.clone();
        let user_email = email.clone();
        tokio::spawn(async move {
            send_welcome_email(&state_clone, &user_email).await;
        });
    }

    // Send notification email to site owner (fire-and-forget)
    {
        let state_clone = state.clone();
        let member_name = name.clone();
        let member_email = email.clone();
        let new_user_id = user_id.clone();
        tokio::spawn(async move {
            crate::services::staff_notifications::notify_free_signup(
                &state_clone, &member_name, &member_email, &new_user_id
            ).await;
        });
    }

    // Redirect to admin dashboard
    Redirect::to("/ghost").into_response()
}


/// Send a welcome email to the newly signed-up user
async fn send_welcome_email(
    state: &AppState,
    user_email: &str,
) {
    let site_url = crate::helpers::get_site_url();

    let site_title = state.settings.get_string("title").await
        .unwrap_or(Some("Ghost".to_string()))
        .unwrap_or("Ghost".to_string());

    let email_data = json!({
        "siteUrl": site_url,
        "ownerEmail": user_email
    });

    let render_result = state.hbs.read().await.render("emails/welcome", &email_data);

    match render_result {
        Ok(html_body) => {
            let subject = format!("Welcome to {}", site_title);
            if let Err(e) = state.mailer.send_email(user_email, &subject, &html_body).await {
                tracing::error!("Failed to send welcome email to {}: {:?}", user_email, e);
            }
        }
        Err(e) => {
            tracing::error!("Failed to render welcome email template: {:?}", e);
        }
    }
}
